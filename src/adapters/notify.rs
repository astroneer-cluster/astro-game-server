use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Notifications {}

#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Status {}

pub struct Reporter;

impl Reporter {
    pub fn new(_notifications: Notifications, _status: Status) -> Result<Self> {
        todo!()
    }

    pub fn event(&self, _name: &str, _message: &str) {}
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
            let reporter = Reporter::new(notifications, Status::default()).unwrap();
            reporter.event("command", "ignored");
            reporter.event("player_join", "A \"quoted\" name joined");
        }
        let request = server.receive();
        assert!(request.line.starts_with("POST /fixture "));
        assert_eq!(request.body["username"], "Test world");
        let embed = &request.body["embeds"][0];
        assert_eq!(embed["title"], ":inbox_tray: A \"quoted\" name joined");
        assert_eq!(embed["fields"][0]["value"], "player_join");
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
        let reporter = Reporter::new(notifications, Status::default()).unwrap();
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
            let reporter = Reporter::new(Notifications::default(), status).unwrap();
            reporter.event("start", "Server started!");
            for _ in 0..2 {
                let request = server.receive();
                assert!(request.line.starts_with("GET /heartbeat?token=fixture&status=up&msg="));
            }
            reporter.event("shutdown", "Server shut down");
        }
        assert!(server.receive().line.contains("status=down&msg="));
    }

    #[test]
    fn disabled_reporting_does_not_require_a_valid_endpoint() {
        let status = toml::from_str("EndpointURL = 'invalid'").unwrap();
        let reporter = Reporter::new(Notifications::default(), status).unwrap();
        reporter.event("start", "Server started");
    }
}
