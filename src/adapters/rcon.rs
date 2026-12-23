use std::{
    io::{Read, Write},
    net::{Ipv4Addr, TcpStream},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;

use crate::domain::console::{Command, Snapshot};

const TIMEOUT: Duration = Duration::from_millis(750);
const MAX_REPLY: usize = 256 * 1024;

pub struct Rcon {
    port: u16,
    password: String,
    previous: Option<Snapshot>,
    pending: Option<Session>,
}

impl Rcon {
    pub fn new(port: u16, password: String) -> Self {
        Self {
            port,
            password,
            previous: None,
            pending: None,
        }
    }

    fn connect(&mut self) -> Result<Session> {
        self.pending = None;
        let address = (Ipv4Addr::LOCALHOST, self.port).into();
        let stream =
            TcpStream::connect_timeout(&address, TIMEOUT).context("Connecting to game RCON")?;
        stream.set_write_timeout(Some(TIMEOUT))?;
        let mut session = Session(stream);
        session.send(&self.password)?;
        Ok(session)
    }

    // Save and shutdown have no acknowledgement. Keep the socket open while
    // the game consumes the command and isolate any late reply from queries.
    fn send_once(&mut self, command: &str) -> Result<()> {
        let mut session = self.connect()?;
        session.send(command)?;
        self.pending = Some(session);
        Ok(())
    }

    pub fn shutdown(&mut self) -> Result<()> {
        self.send_once("DSServerShutdown")
    }

    pub fn poll(&mut self) -> Result<Vec<(&'static str, String)>> {
        let mut session = self.connect()?;
        let players = session.players()?;
        let saves = session.saves()?;
        let current = Snapshot {
            online: players
                .into_iter()
                .filter(|p| p.in_game)
                .map(|p| (p.player_guid, p.player_name))
                .collect(),
            saved_at: saves
                .game_list
                .into_iter()
                .find(|game| Some(&game.name) == saves.active_save_name.as_ref())
                .map(|game| game.date),
            active_save: saves.active_save_name.filter(|name| !name.is_empty()),
        };
        let events = self
            .previous
            .as_ref()
            .map(|last| current.changes_since(last))
            .unwrap_or_default();
        self.previous = Some(current);
        Ok(events)
    }

    pub fn execute(&mut self, line: &str) -> Result<String> {
        match Command::parse(line)? {
            Command::Message(message) => Ok(message),
            Command::Info => self.connect()?.info(),
            Command::List(category) => {
                let players: Vec<_> = self
                    .connect()?
                    .players()?
                    .into_iter()
                    .filter(|p| {
                        p.in_game
                            && category.is_none_or(|c| p.player_category.as_deref() == Some(c))
                    })
                    .map(|p| format!("{} ({})", p.player_name, p.player_guid))
                    .collect();
                Ok(format!(
                    "Online players ({})\n{}",
                    players.len(),
                    players.join("\n")
                ))
            }
            Command::Player(key) => {
                let player = self.connect()?.player(&key)?;
                Ok(format!(
                    "Name: {}\nGUID: {}\nCategory: {}\nOnline: {}",
                    player.player_name,
                    player.player_guid,
                    player.player_category.as_deref().unwrap_or("unknown"),
                    player.in_game
                ))
            }
            Command::SetCategory(key, category) => {
                let mut session = self.connect()?;
                let name = session.player(&key)?.player_name;
                ensure!(
                    !name.is_empty() && !name.chars().any(char::is_control),
                    "Invalid player name"
                );
                let quoted = serde_json::to_string(&name)?;
                session.action(&format!(
                    "DSSetPlayerCategoryForPlayerName {quoted} {category}"
                ))?;
                Ok("Changed player category".into())
            }
            Command::Kick(key) => {
                let mut session = self.connect()?;
                let player = session.player(&key)?;
                ensure!(player.in_game, "Player is offline");
                let guid = player.player_guid;
                ensure!(
                    !guid.is_empty()
                        && guid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'),
                    "Invalid player GUID"
                );
                session.confirm_text(
                    &format!("DSKickPlayerGuid {guid}"),
                    b"UAstroServerCommExecutor::DSKickPlayerGuid",
                    b"kicked",
                )?;
                Ok("Kicked player".into())
            }
            Command::Whitelist(enabled) => self.connect()?.whitelist(enabled),
            Command::Saves => {
                let saves = self.connect()?.saves()?;
                let mut lines = vec!["Savegames".to_owned()];
                for game in saves.game_list {
                    let active = Some(&game.name) == saves.active_save_name.as_ref();
                    let marker = if active { "*" } else { "-" };
                    let creative = if game.creative == Some(true) {
                        " (creative)"
                    } else {
                        ""
                    };
                    lines.push(format!("{marker} {} [{}]{creative}", game.name, game.date));
                }
                Ok(lines.join("\n"))
            }
            Command::Save(name) => {
                let command = name
                    .map(|s| format!("DSSaveGame \"{s}\""))
                    .unwrap_or_else(|| "DSSaveGame".into());
                self.send_once(&command)?;
                Ok("Saving the game...".into())
            }
            Command::Load(name) => {
                let mut session = self.connect()?;
                let saves = session.saves()?;
                ensure!(
                    saves.active_save_name.as_ref() != Some(&name),
                    "Save already loaded"
                );
                ensure!(
                    saves.game_list.iter().any(|game| game.name == name),
                    "Save not found"
                );
                session.action(&format!("DSLoadGame \"{name}\""))?;
                Ok("Loading save...".into())
            }
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Player {
    player_guid: String,
    player_name: String,
    player_category: Option<String>,
    in_game: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saves {
    active_save_name: Option<String>,
    game_list: Vec<Game>,
}

#[derive(Deserialize)]
struct Game {
    name: String,
    date: String,
    #[serde(rename = "bHasBeenFlaggedAsCreativeModeSave")]
    creative: Option<bool>,
}

struct Session(TcpStream);

impl Session {
    fn send(&mut self, line: &str) -> Result<()> {
        ensure!(!line.contains(['\n', '\r', '\0']), "Invalid RCON line");
        self.0
            .write_all(format!("{line}\n").as_bytes())
            .context("Writing to game RCON")
    }

    // Replies may span reads and need not end in a newline. Bound both the
    // total time and bytes so a slow peer cannot delay signal handling.
    fn request<T>(
        &mut self,
        command: &str,
        parse: impl Fn(&[u8]) -> Result<Option<T>>,
    ) -> Result<T> {
        self.send(command)?;
        let deadline = Instant::now() + TIMEOUT;
        let mut bytes = Vec::new();
        let mut chunk = [0; 4096];
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .context("RCON timed out")?;
            self.0.set_read_timeout(Some(remaining))?;
            let count = self.0.read(&mut chunk).context("Reading game RCON")?;
            ensure!(
                count > 0 && bytes.len() + count <= MAX_REPLY,
                "Incomplete or oversized RCON response"
            );
            bytes.extend_from_slice(&chunk[..count]);
            if let Some(reply) = parse(&bytes)? {
                return Ok(reply);
            }
        }
    }

    fn query<T: DeserializeOwned>(&mut self, command: &str) -> Result<T> {
        self.request(command, |bytes| match serde_json::from_slice(bytes) {
            Ok(value) => Ok(Some(value)),
            Err(error) if error.is_eof() => Ok(None),
            Err(_) => bail!("Invalid RCON response"),
        })
    }

    fn action(&mut self, command: &str) -> Result<()> {
        #[derive(Deserialize)]
        struct Reply {
            status: bool,
        }
        ensure!(
            self.query::<Reply>(command)?.status,
            "RCON command rejected"
        );
        Ok(())
    }

    fn confirm_text(&mut self, command: &str, prefix: &[u8], success: &[u8]) -> Result<()> {
        self.request(command, |bytes| {
            let text = bytes.trim_ascii();
            if text.starts_with(prefix) && text.ends_with(success) {
                return Ok(Some(()));
            }
            ensure!(
                !text.contains(&b'\n') && !bytes.ends_with(b"\n"),
                "RCON command rejected"
            );
            Ok(None)
        })
    }

    fn players(&mut self) -> Result<Vec<Player>> {
        #[derive(Deserialize)]
        struct Players {
            #[serde(rename = "playerInfo")]
            players: Vec<Player>,
        }
        Ok(self.query::<Players>("DSListPlayers")?.players)
    }

    fn player(&mut self, key: &str) -> Result<Player> {
        let mut matches = self
            .players()?
            .into_iter()
            .filter(|p| p.player_guid == key || p.player_name == key);
        let player = matches.next().context("Unknown player")?;
        ensure!(matches.next().is_none(), "Ambiguous player. Use a GUID.");
        Ok(player)
    }

    fn saves(&mut self) -> Result<Saves> {
        self.query("DSListGames")
    }

    fn whitelist(&mut self, requested: Option<bool>) -> Result<String> {
        let stats: Value = self.query("DSServerStatistics")?;
        let current = stats["isEnforcingWhitelist"]
            .as_bool()
            .context("Missing whitelist status")?;
        let enabled = requested.unwrap_or(current);
        if enabled != current {
            self.confirm_text(
                &format!("DSSetDenyUnlisted {enabled}"),
                b"UAstroServerCommExecutor::DSSetDenyUnlisted: SetDenyUnlistedPlayers",
                b"1",
            )?;
        }
        Ok(format!(
            "Whitelist {}",
            if enabled { "enabled" } else { "disabled" }
        ))
    }

    fn info(&mut self) -> Result<String> {
        let stats: Value = self.query("DSServerStatistics")?;
        let mut lines = Vec::new();
        // Never dump an arbitrary server reply or a URL with a query string.
        for (field, label) in [
            ("serverName", "Server"),
            ("build", "Build"),
            ("ownerName", "Owner"),
            ("hasServerPassword", "Has password"),
            ("isEnforcingWhitelist", "Whitelist"),
            ("creativeMode", "Creative mode"),
            ("saveGameName", "Save game"),
            ("playersInGame", "Players"),
            ("maxInGamePlayers", "Player limit"),
            ("averageFPS", "Average FPS"),
        ] {
            match &stats[field] {
                Value::String(value) => lines.push(format!("{label}: {value}")),
                value @ (Value::Number(_) | Value::Bool(_)) => {
                    lines.push(format!("{label}: {value}"))
                }
                _ => {}
            }
        }
        ensure!(!lines.is_empty(), "Missing server statistics");
        Ok(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
        time::Duration,
    };

    use super::*;

    const PLAYERS: &str = r#"{"playerInfo":[
        {"playerName":"Ada A","playerGuid":"a-1","inGame":true,"playerCategory":"Admin"},
        {"playerName":"Bo","playerGuid":"b-2","inGame":false,"playerCategory":"Admin"},
        {"playerName":"Cal","playerGuid":"c-3","inGame":true,"playerCategory":"Unlisted"}
    ]}"#;
    const SAVES: &str = r#"{"activeSaveName":"Home","gameList":[
        {"name":"Home","date":"2026.12.22-12.13.14"},
        {"name":"Next World","date":"2026.12.20-12.13.14"}
    ]}"#;

    type Session = Vec<(&'static str, &'static str)>;

    fn fixture(sessions: Vec<Session>) -> (Rcon, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            for session in sessions {
                let (stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut socket = BufReader::new(stream);
                let mut line = String::new();
                socket.read_line(&mut line).unwrap();
                assert_eq!(line, "test-password\n");
                for (command, reply) in session {
                    line.clear();
                    socket.read_line(&mut line).unwrap();
                    assert_eq!(line, format!("{command}\n"));
                    socket.get_mut().write_all(reply.as_bytes()).unwrap();
                }
            }
        });
        (Rcon::new(port, "test-password".into()), server)
    }

    #[test]
    fn shutdown_and_save_send_authenticated_commands_without_waiting_for_replies() {
        let (mut rcon, server) = fixture(vec![
            vec![("DSSaveGame", "")],
            vec![("DSSaveGame \"World 1\"", "")],
            vec![("DSServerShutdown", "")],
        ]);
        rcon.execute("savegame save").unwrap();
        rcon.execute("save 'World 1'").unwrap();
        rcon.shutdown().unwrap();
        server.join().unwrap();
    }

    #[test]
    fn resolves_players_by_name_or_guid_and_filters_out_offline_players() {
        let players = ("DSListPlayers", PLAYERS);
        let (mut rcon, server) = fixture(vec![
            vec![players],
            vec![players],
            vec![
                players,
                (
                    "DSSetPlayerCategoryForPlayerName \"Ada A\" Whitelisted",
                    r#"{"status":true}"#,
                ),
            ],
            vec![
                players,
                (
                    "DSKickPlayerGuid a-1",
                    "UAstroServerCommExecutor::DSKickPlayerGuid: Player kicked\n",
                ),
            ],
        ]);
        let listed = rcon.execute("list admin").unwrap();
        assert!(listed.contains("Ada A"));
        assert!(!listed.contains("Bo") && !listed.contains("Cal"));
        assert!(rcon.execute("player get b-2").unwrap().contains("Bo"));
        rcon.execute("player set a-1 whitelisted").unwrap();
        rcon.execute("kick 'Ada A'").unwrap();
        server.join().unwrap();
    }

    #[test]
    fn only_loads_an_existing_inactive_save_and_checks_the_reply() {
        let games = ("DSListGames", SAVES);
        let (mut rcon, server) = fixture(vec![
            vec![games],
            vec![games],
            vec![games],
            vec![games, ("DSLoadGame \"Next World\"", r#"{"status":false}"#)],
            vec![games, ("DSLoadGame \"Next World\"", r#"{"status":true}"#)],
        ]);
        assert!(rcon.execute("savegame list").unwrap().contains("Home"));
        assert!(rcon.execute("load Home").is_err());
        assert!(rcon.execute("load Unknown").is_err());
        assert!(rcon.execute("load 'Next World'").is_err());
        rcon.execute("savegame load 'Next World'").unwrap();
        server.join().unwrap();
    }

    #[test]
    fn help_and_wine_safety_warnings_work_offline() {
        let mut rcon = Rcon::new(0, String::new());
        assert!(rcon.execute("help").unwrap().contains("shutdown"));
        assert!(rcon.execute("help player set").unwrap().contains("admin"));
        assert!(rcon.execute("savegame new Test").unwrap().contains("Wine"));
        assert!(rcon.execute("restart").unwrap().contains("restart"));
    }

    #[test]
    fn whitelist_uses_statistics_and_errors_do_not_echo_untrusted_replies() {
        let stats = ("DSServerStatistics", r#"{"isEnforcingWhitelist":false}"#);
        let (mut rcon, server) = fixture(vec![
            vec![stats],
            vec![
                stats,
                (
                    "DSSetDenyUnlisted true",
                    "UAstroServerCommExecutor::DSSetDenyUnlisted: SetDenyUnlistedPlayers 1\n",
                ),
            ],
            vec![("DSServerStatistics", "invalid password: sensitive")],
        ]);
        assert!(
            rcon.execute("whitelist status")
                .unwrap()
                .contains("disabled")
        );
        rcon.execute("whitelist enable").unwrap();
        let error = rcon.execute("info").unwrap_err();
        let message = format!("{error:#}");
        assert!(!message.contains("test-password") && !message.contains("sensitive"));
        server.join().unwrap();
    }

    #[test]
    fn polls_complete_snapshots_and_reports_player_swaps_saves_and_world_changes() {
        let players = ("DSListPlayers", PLAYERS);
        let swapped = (
            "DSListPlayers",
            r#"{"playerInfo":[
            {"playerName":"Ada A","playerGuid":"a-1","inGame":true},
            {"playerName":"Bo","playerGuid":"b-2","inGame":true}
        ]}"#,
        );
        let saved = (
            "DSListGames",
            r#"{"activeSaveName":"Home","gameList":[
            {"name":"Home","date":"2026.12.22-12.15.14"}
        ]}"#,
        );
        let (mut rcon, server) = fixture(vec![
            vec![players, ("DSListGames", SAVES)],
            vec![swapped, ("DSListGames", "bad response")],
            vec![swapped, saved],
            vec![swapped, saved],
            vec![
                swapped,
                ("DSListGames", r#"{"activeSaveName":"Next","gameList":[]}"#),
            ],
        ]);
        assert!(rcon.poll().unwrap().is_empty());
        assert!(rcon.poll().is_err());
        let events = rcon.poll().unwrap();
        assert_eq!(events.len(), 3);
        assert!(
            events
                .iter()
                .any(|(key, text)| *key == "player_join" && text.contains("Bo"))
        );
        assert!(
            events
                .iter()
                .any(|(key, text)| *key == "player_leave" && text.contains("Cal"))
        );
        assert!(events.iter().any(|(key, _)| *key == "save"));
        assert!(rcon.poll().unwrap().is_empty());
        assert_eq!(rcon.poll().unwrap()[0].0, "savegame_change");
        server.join().unwrap();
    }
}
