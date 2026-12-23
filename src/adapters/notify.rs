use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    thread,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::network::http_client;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Notifications {
    method: String,
    name: String,
    #[serde(rename = "EventWhitelist")]
    whitelist: Vec<String>,
    discord: Option<Discord>,
    ntfy: Option<Ntfy>,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            method: String::new(),
            name: "Astroneer Dedicated Server".into(),
            whitelist: [
                "message",
                "start",
                "registered",
                "shutdown",
                "crash",
                "player_join",
                "player_leave",
                "command",
                "save",
                "savegame_change",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            discord: None,
            ntfy: None,
        }
    }
}

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Discord {
    #[serde(rename = "webhookURL")]
    webhook: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Ntfy {
    topic: String,
    #[serde(rename = "serverURL")]
    server: String,
}

impl Default for Ntfy {
    fn default() -> Self {
        Self {
            topic: String::new(),
            server: "https://ntfy.sh".into(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    #[serde(rename = "SendStatus")]
    enabled: bool,
    #[serde(rename = "Interval")]
    interval: u64,
    #[serde(rename = "EndpointURL")]
    endpoint: String,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            enabled: false,
            interval: 120,
            endpoint: String::new(),
        }
    }
}

enum Channel {
    Discord(Discord),
    Ntfy(Ntfy),
}

impl Channel {
    fn send(&self, client: &Client, name: &str, version: &str, event: &str, message: &str) {
        let (emoji, color, priority) = match event {
            "start" => ("green_square", 3256064, 4),
            "registered" => ("white_check_mark", 10526880, 3),
            "shutdown" => ("orange_square", 14440960, 4),
            "crash" => ("red_square", 13764616, 5),
            "player_join" => ("inbox_tray", 41160, 3),
            "player_leave" => ("outbox_tray", 6553800, 3),
            "command" => ("wrench", 15118080, 3),
            "save" => ("file_cabinet", 7274240, 2),
            "savegame_change" => ("card_index_dividers", 15118080, 2),
            _ => ("information_source", 10526880, 2),
        };
        let request = match self {
            Self::Discord(cfg) => client.post(&cfg.webhook).json(&json!({
                "username": name,
                "avatar_url": "https://astroneer.wiki.gg/images/7/74/Icon_Astroneer.png",
                "allowed_mentions": {"parse":[]},
                "flags": 4096,
                "embeds": [{
                    "title": format!(":{emoji}: {message}"),
                    "color": color,
                    "fields": [
                        {"name":"Event", "value": event, "inline": true},
                        {"name":"Version", "value": version, "inline": true}
                    ],
                    "author": {"name":"Server Notification"},
                    "footer": {"text": concat!("AstroTuxLauncher v", env!("CARGO_PKG_VERSION"))}
                }]
            })),
            Self::Ntfy(cfg) => client.post(&cfg.server).json(&json!({
                "topic": cfg.topic,
                "message": name,
                "title": message,
                "tags": [emoji, event, "AstroTuxLauncher"],
                "priority": priority,
            })),
        };
        if !request
            .send()
            .is_ok_and(|response| response.status().is_success())
        {
            // HTTP error messages can include secret webhook paths.
            eprintln!("Could not send launcher notification");
        }
    }
}

impl Status {
    fn run(&self, client: Client, updates: Receiver<&'static str>, cancel: Arc<AtomicBool>) {
        let interval = Duration::from_secs(self.interval);
        let mut running = false;
        while !cancel.load(Ordering::Relaxed) {
            let transition = if running {
                match updates.recv_timeout(interval) {
                    Ok(event) => event,
                    Err(RecvTimeoutError::Timeout) => "start",
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            } else if let Ok(event) = updates.recv() {
                event
            } else {
                break;
            };
            let (status, message) = match transition {
                "start" => ("up", "Server is running"),
                "shutdown" => ("down", "Server shut down gracefully"),
                _ => ("down", "Server crashed"),
            };
            running = status == "up";
            let result = client
                .get(&self.endpoint)
                .query(&[("status", status), ("msg", message)])
                .send();
            if !result.is_ok_and(|r| {
                r.status().is_success() && r.json::<Value>().is_ok_and(|v| v["ok"] == true)
            }) {
                eprintln!("Could not confirm launcher status update");
            }
        }
    }
}

// A slow notification provider must never stall the server, its heartbeat or shutdown.
struct Worker<T> {
    sender: Option<SyncSender<T>>,
    drained: Receiver<()>,
    cancelled: Arc<AtomicBool>,
}

impl<T: Send + 'static> Worker<T> {
    fn spawn(work: impl FnOnce(Receiver<T>, Arc<AtomicBool>) + Send + 'static) -> Result<Self> {
        let (sender, receiver) = mpsc::sync_channel(32);
        let (done, drained) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel = cancelled.clone();
        thread::Builder::new()
            .spawn(move || {
                work(receiver, cancel);
                let _ = done.send(());
            })
            .context("start launcher reporting worker")?;
        Ok(Self {
            sender: Some(sender),
            drained,
            cancelled,
        })
    }

    fn enqueue(&self, event: T) {
        if let Some(sender) = &self.sender
            && sender.try_send(event).is_err()
        {
            eprintln!("Launcher reporting queue unavailable, dropping event");
        }
    }
}

impl<T> Drop for Worker<T> {
    fn drop(&mut self) {
        self.sender.take();
        if self.drained.recv_timeout(Duration::from_secs(2)).is_err() {
            self.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

pub struct Reporter {
    whitelist: Vec<String>,
    notifications: Option<Worker<(String, String)>>,
    heartbeat: Option<Worker<&'static str>>,
}

impl Reporter {
    pub fn new(notifications: Notifications, status: Status, version: &str) -> Result<Self> {
        let Notifications {
            method,
            name,
            whitelist,
            discord,
            ntfy,
        } = notifications;
        let channel = match method.as_str() {
            "discord" => discord
                .filter(|cfg| !cfg.webhook.trim().is_empty())
                .map(Channel::Discord),
            "ntfy" => ntfy
                .filter(|cfg| !cfg.topic.trim().is_empty())
                .map(Channel::Ntfy),
            _ => None,
        };
        let notifications = if let Some(channel) = channel {
            let client = http_client()?;
            let version = version.to_owned();
            Some(Worker::<(String, String)>::spawn(move |events, cancel| {
                for (event, message) in events {
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    channel.send(&client, &name, &version, &event, &message);
                }
            })?)
        } else {
            if !method.is_empty() {
                eprintln!("Incomplete or unsupported notification settings, delivery disabled");
            }
            None
        };
        let heartbeat = if status.enabled {
            ensure!(
                status.interval > 0,
                "launcher status Interval must be positive"
            );
            ensure!(
                !status.endpoint.trim().is_empty(),
                "missing launcher status EndpointURL"
            );
            let client = http_client()?;
            Some(Worker::spawn(move |events, cancel| {
                status.run(client, events, cancel)
            })?)
        } else {
            None
        };
        Ok(Self {
            whitelist,
            notifications,
            heartbeat,
        })
    }

    pub fn event(&self, name: &str, message: &str) {
        if let Some(worker) = &self.heartbeat {
            match name {
                "start" => worker.enqueue("start"),
                "crash" => worker.enqueue("crash"),
                "shutdown" => worker.enqueue("shutdown"),
                _ => (),
            }
        }
        if let Some(worker) = &self.notifications
            && self.whitelist.iter().any(|event| event == name)
        {
            worker.enqueue((name.to_owned(), message.to_owned()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Notifications, Reporter, Status};
    use crate::adapters::network::http_double::Server;
    use serde_json::json;

    #[test]
    fn discord_sends_only_allowed_events_and_escapes_player_names() {
        let server = Server::start(vec![(200, json!({}))]);
        let notifications = toml::from_str(&format!(
            r#"
            method = "discord"
            name = "Test world"
            EventWhitelist = ["player_join"]
            [discord]
            webhookURL = "{}/fixture"
            "#,
            server.url
        ))
        .unwrap();
        {
            let reporter = Reporter::new(notifications, Status::default(), "1.2").unwrap();
            reporter.event("command", "ignored");
            reporter.event("player_join", "A \"quoted\" name joined");
        }
        let request = server.receive();
        assert!(request.line.starts_with("POST /fixture "));
        assert_eq!(request.body["username"], "Test world");
        let embed = &request.body["embeds"][0];
        assert_eq!(embed["title"], ":inbox_tray: A \"quoted\" name joined");
        assert_eq!(embed["fields"][0]["value"], "player_join");
        assert_eq!(embed["fields"][1]["value"], "1.2");
    }

    #[test]
    fn ntfy_crash_uses_the_configured_topic_and_high_priority() {
        let server = Server::start(vec![(200, json!({}))]);
        let notifications = toml::from_str(&format!(
            r#"
            method = "ntfy"
            [ntfy]
            topic = "fixture"
            serverURL = "{}"
            "#,
            server.url
        ))
        .unwrap();
        let reporter = Reporter::new(notifications, Status::default(), "1.2").unwrap();
        reporter.event("crash", "Server crashed");
        let request = server.receive();
        assert_eq!(request.body["topic"], "fixture");
        assert_eq!(request.body["priority"], 5);
        assert_eq!(request.body["message"], "Astroneer Dedicated Server");
        assert_eq!(request.body["title"], "Server crashed");
        assert_eq!(request.body["tags"][1], "crash");
    }

    #[test]
    fn opt_in_heartbeat_repeats_until_shutdown_then_drains() {
        let server = Server::start(vec![(200, json!({"ok":true})); 3]);
        let status = toml::from_str(&format!(
            r#"
            SendStatus = true
            Interval = 1
            EndpointURL = "{}/heartbeat?token=fixture"
            "#,
            server.url
        ))
        .unwrap();
        {
            let reporter = Reporter::new(Notifications::default(), status, "1.2").unwrap();
            reporter.event("start", "Server started!");
            for _ in 0..2 {
                let request = server.receive();
                assert!(
                    request
                        .line
                        .starts_with("GET /heartbeat?token=fixture&status=up&msg=")
                );
            }
            reporter.event("shutdown", "Server shut down");
        }
        assert!(server.receive().line.contains("status=down&msg="));
    }

    #[test]
    fn disabled_reporting_does_not_require_a_valid_endpoint() {
        let status = toml::from_str("EndpointURL = 'invalid'").unwrap();
        let reporter = Reporter::new(Notifications::default(), status, "1.2").unwrap();
        reporter.event("start", "Server started");
    }
}
