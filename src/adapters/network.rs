use std::net::Ipv4Addr;

use anyhow::Result;

pub fn public_ip() -> Result<Ipv4Addr> {
    todo!()
}

pub fn check(_ip: Ipv4Addr, _port: u16, _console_port: u16) {}

fn local_udp(_listener: &std::net::UdpSocket, _ip: Ipv4Addr) -> std::io::Result<bool> {
    todo!()
}

fn answer_probe(_listener: &std::net::UdpSocket) -> std::io::Result<bool> {
    todo!()
}

pub struct PlayFab;

impl PlayFab {
    pub fn prepare(_guid: &str, _ip: Ipv4Addr, _port: u16) -> Result<Self> {
        todo!()
    }

    fn prepare_at(_base: &str, _guid: &str, _ip: Ipv4Addr, _port: u16) -> Result<Self> {
        todo!()
    }

    pub fn registered(&self) -> Result<bool> {
        todo!()
    }
}

fn public_ip_at(_url: &str) -> Result<Ipv4Addr> {
    todo!()
}

#[cfg(test)]
pub(super) mod http_double;

#[cfg(test)]
mod tests {
    use super::{PlayFab, http_double::Server, public_ip_at};
    use serde_json::json;
    use std::{net::{Ipv4Addr, UdpSocket}, time::Duration};

    const IP: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 3);

    #[test]
    fn udp_check_reaches_the_game_port_and_answers_only_the_expected_probe() {
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        listener.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        assert!(super::local_udp(&listener, Ipv4Addr::LOCALHOST).unwrap());

        let remote = UdpSocket::bind("127.0.0.1:0").unwrap();
        remote.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        remote.connect(listener.local_addr().unwrap()).unwrap();
        remote.send(b"unrelated").unwrap();
        assert!(!super::answer_probe(&listener).unwrap());
        let mut probe = [0; 25];
        probe[0] = 1;
        probe[24] = 8;
        remote.send(&probe).unwrap();
        assert!(super::answer_probe(&listener).unwrap());
        let mut buf = [0; 100];
        let size = remote.recv(&mut buf).unwrap();
        assert_eq!(&buf[..size], b"Hello from AstroTuxLauncher");
    }

    #[test]
    fn public_ip_requires_an_ipv4_answer() {
        let server = Server::start(vec![
            (200, json!({"ip":"192.0.2.3"})),
            (200, json!({"ip":"::1"})),
        ]);
        assert_eq!(public_ip_at(&server.url).unwrap(), IP);
        assert!(public_ip_at(&server.url).is_err());
    }

    #[test]
    fn creates_missing_account_and_requires_a_fresh_matching_lobby() {
        let stale = json!({"LobbyID":"stale", "Tags":{"gameId":"192.0.2.3:8777"}});
        let other = json!({"LobbyID":"other", "Tags":{"gameId":"192.0.2.3:8778"}});
        let fresh = json!({"LobbyID":"fresh", "Tags":{"gameId":"192.0.2.3:8777"}});
        let server = Server::start(vec![
            (200, json!({"Healthy":true})),
            (400, json!({"code":400, "error":"AccountNotFound"})),
            (200, json!({"status":"OK", "data":{"SessionTicket":"ticket"}})),
            (200, json!({"status":"OK", "data":{"Games":[stale, other]}})),
            (500, json!({"status":"Error"})),
            (200, json!({"status":"OK", "data":{"Games":[stale, other]}})),
            (200, json!({"status":"OK", "data":{"Games":[stale, fresh]}})),
        ]);

        let client = PlayFab::prepare_at(&server.url, "fixture", IP, 8777).unwrap();
        assert!(!client.registered().unwrap());
        assert!(client.registered().unwrap());
        assert!(server.receive().line.starts_with("GET /healthstatus "));
        for create in [false, true] {
            let login = server.receive();
            assert!(login.line.starts_with("POST /Client/LoginWithCustomID?sdk=UE4MKPL-1.49.201027 "));
            assert_eq!(
                login.body,
                json!({"CreateAccount":create, "CustomId":"fixture", "TitleId":"5EA1"})
            );
        }
        let games = server.receive();
        assert!(games.line.starts_with("POST /Client/GetCurrentGames?"));
        assert!(games.headers.to_lowercase().contains("x-authorization: ticket"));
        assert_eq!(games.body["TagFilter"]["Includes"][0]["Data"]["gameId"], "192.0.2.3:8777");
        let cleanup = server.receive();
        assert!(cleanup.line.starts_with("POST /Client/ExecuteCloudScript?"));
        assert_eq!(cleanup.body["FunctionName"], "deregisterDedicatedServer");
        assert_eq!(cleanup.body["FunctionParameter"]["lobbyId"], "stale");
        for _ in 0..2 {
            assert!(server.receive().line.starts_with("POST /Client/GetCurrentGames?"));
        }
    }

    #[test]
    fn rejects_failed_lobby_snapshot_without_disclosing_secrets() {
        let server = Server::start(vec![
            (200, json!({"Healthy":true})),
            (200, json!({"status":"OK", "data":{"SessionTicket":"secret-ticket"}})),
            (200, json!({"status":"Error", "errorMessage":"secret-ticket", "data":{"Games":[]}})),
        ]);
        let error = PlayFab::prepare_at(&server.url, "secret-guid", IP, 8777)
            .err()
            .expect("failed snapshot must block launch");
        assert!(!format!("{error:#}").contains("secret"));
        server.receive();
        server.receive();
        assert!(server.receive().line.starts_with("POST /Client/GetCurrentGames?"));
    }

    #[test]
    fn refuses_unhealthy_playfab_before_login() {
        let server = Server::start(vec![(200, json!({"Healthy":false}))]);
        let error = PlayFab::prepare_at(&server.url, "fixture", IP, 8777)
            .err()
            .expect("unhealthy API must block launch");
        assert!(format!("{error:#}").to_lowercase().contains("health"));
    }
}
