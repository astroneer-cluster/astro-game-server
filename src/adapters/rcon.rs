use anyhow::Result;

pub struct Rcon;

impl Rcon {
    pub fn new(_port: u16, _password: String) -> Self {
        Self
    }

    pub fn shutdown(&mut self) -> Result<()> {
        todo!()
    }

    pub fn poll(&mut self) -> Result<Vec<(&'static str, String)>> {
        todo!()
    }

    pub fn execute(&mut self, _line: &str) -> Result<String> {
        todo!()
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
                stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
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
                ("DSSetPlayerCategoryForPlayerName \"Ada A\" Whitelisted", r#"{"status":true}"#),
            ],
            vec![
                players,
                ("DSKickPlayerGuid a-1", "UAstroServerCommExecutor::DSKickPlayerGuid: Player kicked\n"),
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
                ("DSSetDenyUnlisted true", "UAstroServerCommExecutor::DSSetDenyUnlisted: SetDenyUnlistedPlayers 1\n"),
            ],
            vec![("DSServerStatistics", "invalid password: sensitive")],
        ]);
        assert!(rcon.execute("whitelist status").unwrap().contains("disabled"));
        rcon.execute("whitelist enable").unwrap();
        let error = rcon.execute("info").unwrap_err();
        let message = format!("{error:#}");
        assert!(!message.contains("test-password") && !message.contains("sensitive"));
        server.join().unwrap();
    }

    #[test]
    fn polls_complete_snapshots_and_reports_player_swaps_saves_and_world_changes() {
        let players = ("DSListPlayers", PLAYERS);
        let swapped = ("DSListPlayers", r#"{"playerInfo":[
            {"playerName":"Ada A","playerGuid":"a-1","inGame":true},
            {"playerName":"Bo","playerGuid":"b-2","inGame":true}
        ]}"#);
        let saved = ("DSListGames", r#"{"activeSaveName":"Home","gameList":[
            {"name":"Home","date":"2026.12.22-12.15.14"}
        ]}"#);
        let (mut rcon, server) = fixture(vec![
            vec![players, ("DSListGames", SAVES)],
            vec![swapped, ("DSListGames", "bad response")],
            vec![swapped, saved],
            vec![swapped, saved],
            vec![swapped, ("DSListGames", r#"{"activeSaveName":"Next","gameList":[]}"#)],
        ]);
        assert!(rcon.poll().unwrap().is_empty());
        assert!(rcon.poll().is_err());
        let events = rcon.poll().unwrap();
        assert_eq!(events.len(), 3);
        assert!(events.iter().any(|(key, text)| *key == "player_join" && text.contains("Bo")));
        assert!(events.iter().any(|(key, text)| *key == "player_leave" && text.contains("Cal")));
        assert!(events.iter().any(|(key, _)| *key == "save"));
        assert!(rcon.poll().unwrap().is_empty());
        assert_eq!(rcon.poll().unwrap()[0].0, "savegame_change");
        server.join().unwrap();
    }
}
