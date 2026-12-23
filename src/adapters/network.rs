use std::{
    collections::BTreeSet,
    io,
    net::{Ipv4Addr, TcpStream, UdpSocket},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, ensure};
use reqwest::{
    StatusCode,
    blocking::Client,
    header::{HeaderValue, USER_AGENT},
    redirect::Policy,
};
use serde_json::{Value, json};

const TIMEOUT: Duration = Duration::from_secs(5);
const PLAYFAB: &str = "https://5ea1.playfabapi.com";
const SDK: &str = "UE4MKPL-1.49.201027";

pub(super) fn http_client() -> Result<Client> {
    // Never forward a ticket, webhook body or server identity to a redirect target.
    Client::builder()
        .timeout(TIMEOUT)
        .redirect(Policy::none())
        .user_agent(concat!("AstroTuxLauncher/", env!("CARGO_PKG_VERSION")))
        .build()
        .context("create HTTP client")
}

pub fn public_ip() -> Result<Ipv4Addr> {
    public_ip_at("https://api.ipify.org?format=json").context("discover public IPv4 address")
}

fn get_json(client: &Client, url: &str) -> Result<Value> {
    let response = client.get(url).send()?;
    ensure!(response.status().is_success(), "HTTP {}", response.status());
    Ok(response.json()?)
}

fn public_ip_at(url: &str) -> Result<Ipv4Addr> {
    get_json(&http_client()?, url)?["ip"]
        .as_str()
        .context("missing IP address")?
        .parse()
        .context("invalid IPv4 address")
}

/// Optional diagnostics run before Wine opens the game socket.
pub fn check(ip: Ipv4Addr, port: u16, console_port: u16) {
    if let Err(error) = check_udp(ip, port) {
        eprintln!("Could not verify game UDP port {port}: {error}");
    }
    // Never bind a public TCP listener or transmit console credentials.
    if TcpStream::connect_timeout(&(ip, console_port).into(), TIMEOUT).is_ok() {
        eprintln!(
            "TCP port {console_port} is reachable at the advertised address. Keep RCON private."
        );
    }
}

fn check_udp(ip: Ipv4Addr, port: u16) -> Result<()> {
    let listener = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))?;
    listener.set_read_timeout(Some(TIMEOUT))?;
    let local = local_udp(&listener, ip).unwrap_or(false);
    let client = http_client()?;
    let url = format!("https://astroservercheck.joejoetv.de/api/check?url={ip}:{port}");
    let external = thread::scope(|scope| {
        let probe = scope.spawn(|| answer_probe(&listener));
        let result = get_json(&client, &url);
        matches!(probe.join(), Ok(Ok(true)))
            && result.is_ok_and(|body| body["server"]["network"] == true)
    });
    eprintln!("Game UDP {ip}:{port} reachable locally={local} externally={external}");
    Ok(())
}

fn local_udp(listener: &UdpSocket, ip: Ipv4Addr) -> io::Result<bool> {
    let mut nonce = [0; 16];
    getrandom::fill(&mut nonce).map_err(io::Error::other)?;
    let sender = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    sender.send_to(&nonce, (ip, listener.local_addr()?.port()))?;
    let mut packet = [0; 17];
    let size = listener.recv(&mut packet)?;
    Ok(packet[..size] == nonce)
}

fn answer_probe(listener: &UdpSocket) -> io::Result<bool> {
    let mut expected = [0; 25];
    expected[0] = 1;
    expected[24] = 8;
    let mut packet = [0; 26];
    let (size, address) = listener.recv_from(&mut packet)?;
    if packet[..size] != expected {
        return Ok(false);
    }
    listener.send_to(b"Hello from AstroTuxLauncher", address)?;
    Ok(true)
}

pub struct PlayFab {
    client: Client,
    base: String,
    endpoint: String,
    ticket: HeaderValue,
    previous: BTreeSet<String>,
}

impl PlayFab {
    pub fn prepare(guid: &str, ip: Ipv4Addr, port: u16, stop: &AtomicBool) -> Result<Self> {
        Self::prepare_at(PLAYFAB, guid, ip, port, stop)
    }

    fn prepare_at(
        base: &str,
        guid: &str,
        ip: Ipv4Addr,
        port: u16,
        stop: &AtomicBool,
    ) -> Result<Self> {
        let client = http_client()?;
        let health =
            get_json(&client, &format!("{base}/healthstatus")).context("check PlayFab health")?;
        ensure!(health["Healthy"] == true, "PlayFab is unhealthy");
        let ticket = login(&client, base, guid, stop).context("PlayFab login")?;
        let mut session = Self {
            client,
            base: base.to_owned(),
            endpoint: format!("{ip}:{port}"),
            ticket,
            previous: BTreeSet::new(),
        };
        session.previous = session
            .lobbies()
            .context("snapshot previous PlayFab lobbies")?;
        // Keep the snapshot even if cleanup fails or the lobby remains visible for a while.
        let started = Instant::now();
        for id in &session.previous {
            if started.elapsed() >= TIMEOUT {
                eprintln!("Stopping PlayFab cleanup after reaching the time limit");
                break;
            }
            let request = json!({
                "FunctionName": "deregisterDedicatedServer",
                "FunctionParameter": {"lobbyId":id},
                "GeneratePlayStreamEvent": true
            });
            let result = session.call("ExecuteCloudScript", request);
            if !result.is_ok_and(|data| data["Error"].is_null()) {
                eprintln!("Could not remove an old PlayFab lobby. Waiting for a new lobby.");
            }
        }
        Ok(session)
    }

    pub fn registered(&self) -> Result<bool> {
        Ok(!self.lobbies()?.is_subset(&self.previous))
    }

    fn lobbies(&self) -> Result<BTreeSet<String>> {
        let request = json!({
            "TagFilter": {"Includes": [{"Data": {"gameId": self.endpoint}}]}
        });
        let data = self.call("GetCurrentGames", request)?;
        let games = data["Games"]
            .as_array()
            .context("missing PlayFab Games list")?;
        // Recheck the endpoint before acting on any server returned by the remote filter.
        games
            .iter()
            .filter(|game| game["Tags"]["gameId"] == self.endpoint)
            .map(|game| {
                game["LobbyID"]
                    .as_str()
                    .filter(|id| !id.trim().is_empty())
                    .map(str::to_owned)
                    .context("missing PlayFab lobby ID")
            })
            .collect()
    }

    fn call(&self, method: &str, body: Value) -> Result<Value> {
        let request = playfab_request(&self.client, &self.base, method, &body)
            .header("X-Authorization", self.ticket.clone());
        let (status, mut response) = send(request).with_context(|| format!("PlayFab {method}"))?;
        ensure!(
            status.is_success() && response["status"] == "OK",
            "PlayFab {method} failed (HTTP {status})"
        );
        Ok(response["data"].take())
    }
}

fn playfab_request(
    client: &Client,
    base: &str,
    method: &str,
    body: &Value,
) -> reqwest::blocking::RequestBuilder {
    client
        .post(format!("{base}/Client/{method}?sdk={SDK}"))
        .header("X-PlayFabSDK", SDK)
        .header(
            USER_AGENT,
            "Astro/++UE4+Release-4.23-CL-0 Windows/10.0.19042.1.256.64bit",
        )
        .json(body)
}

fn send(request: reqwest::blocking::RequestBuilder) -> Result<(StatusCode, Value)> {
    let response = request
        .send()
        .map_err(|_| anyhow!("PlayFab request failed"))?;
    Ok((
        response.status(),
        response
            .json()
            .map_err(|_| anyhow!("invalid PlayFab response"))?,
    ))
}

fn login(client: &Client, base: &str, guid: &str, stop: &AtomicBool) -> Result<HeaderValue> {
    ensure!(!guid.trim().is_empty(), "missing server GUID");
    let attempt = |create: bool| {
        let body = json!({"CreateAccount":create, "CustomId":guid, "TitleId":"5EA1"});
        send(playfab_request(client, base, "LoginWithCustomID", &body))
    };
    let retry = |create: bool| -> Result<(StatusCode, Value)> {
        for index in 0..5 {
            ensure!(!stop.load(Ordering::Relaxed), "login cancelled");
            let result = attempt(create);
            if index == 4
                || result.as_ref().is_ok_and(|(status, _)| {
                    !status.is_server_error() && *status != StatusCode::TOO_MANY_REQUESTS
                })
            {
                return result;
            }
            for _ in 0..(10 << index) {
                ensure!(!stop.load(Ordering::Relaxed), "login cancelled");
                thread::sleep(Duration::from_millis(100));
            }
        }
        unreachable!()
    };
    let (mut status, mut response) = retry(false)?;
    if (status == StatusCode::BAD_REQUEST || status.is_success())
        && response["code"] == 400
        && response["error"] == "AccountNotFound"
    {
        (status, response) = retry(true)?;
    }
    ensure!(
        status.is_success() && response["status"] == "OK",
        "login rejected (HTTP {status})"
    );
    let value = response["data"]["SessionTicket"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .context("missing session ticket")?;
    let mut ticket = HeaderValue::from_str(value).context("invalid session ticket")?;
    ticket.set_sensitive(true);
    Ok(ticket)
}

#[cfg(test)]
pub(super) mod http_double;

#[cfg(test)]
mod tests {
    use super::{PlayFab, http_double::Server, public_ip_at};
    use serde_json::json;
    use std::{
        net::{Ipv4Addr, UdpSocket},
        time::Duration,
    };

    const IP: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 3);

    #[test]
    fn udp_check_reaches_the_game_port_and_answers_only_the_expected_probe() {
        let listener = UdpSocket::bind("127.0.0.1:0").unwrap();
        listener
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        assert!(super::local_udp(&listener, Ipv4Addr::LOCALHOST).unwrap());

        let remote = UdpSocket::bind("127.0.0.1:0").unwrap();
        remote
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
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
    fn retries_transient_login_without_creating_an_account() {
        let server = Server::start(vec![
            (200, json!({"Healthy":true})),
            (503, json!({"status":"Error"})),
            (
                200,
                json!({"status":"OK","data":{"SessionTicket":"fixture"}}),
            ),
            (200, json!({"status":"OK","data":{"Games":[]}})),
        ]);
        PlayFab::prepare_at(
            &server.url,
            "fixture",
            IP,
            8777,
            &super::AtomicBool::new(false),
        )
        .unwrap();
        server.receive();
        for _ in 0..2 {
            assert_eq!(server.receive().body["CreateAccount"], false);
        }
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
            (
                200,
                json!({"status":"OK", "data":{"SessionTicket":"ticket"}}),
            ),
            (200, json!({"status":"OK", "data":{"Games":[stale, other]}})),
            (500, json!({"status":"Error"})),
            (200, json!({"status":"OK", "data":{"Games":[stale, other]}})),
            (200, json!({"status":"OK", "data":{"Games":[stale, fresh]}})),
        ]);

        let client = PlayFab::prepare_at(
            &server.url,
            "fixture",
            IP,
            8777,
            &super::AtomicBool::new(false),
        )
        .unwrap();
        assert!(!client.registered().unwrap());
        assert!(client.registered().unwrap());
        assert!(server.receive().line.starts_with("GET /healthstatus "));
        for create in [false, true] {
            let login = server.receive();
            assert!(
                login
                    .line
                    .starts_with("POST /Client/LoginWithCustomID?sdk=UE4MKPL-1.49.201027 ")
            );
            assert_eq!(
                login.body,
                json!({"CreateAccount":create, "CustomId":"fixture", "TitleId":"5EA1"})
            );
        }
        let games = server.receive();
        assert!(games.line.starts_with("POST /Client/GetCurrentGames?"));
        assert!(
            games
                .headers
                .to_lowercase()
                .contains("x-authorization: ticket")
        );
        assert_eq!(
            games.body["TagFilter"]["Includes"][0]["Data"]["gameId"],
            "192.0.2.3:8777"
        );
        let cleanup = server.receive();
        assert!(cleanup.line.starts_with("POST /Client/ExecuteCloudScript?"));
        assert_eq!(cleanup.body["FunctionName"], "deregisterDedicatedServer");
        assert_eq!(cleanup.body["FunctionParameter"]["lobbyId"], "stale");
        for _ in 0..2 {
            assert!(
                server
                    .receive()
                    .line
                    .starts_with("POST /Client/GetCurrentGames?")
            );
        }
    }

    #[test]
    fn rejects_failed_lobby_snapshot_without_disclosing_secrets() {
        let server = Server::start(vec![
            (200, json!({"Healthy":true})),
            (
                200,
                json!({"status":"OK", "data":{"SessionTicket":"secret-ticket"}}),
            ),
            (
                200,
                json!({"status":"Error", "errorMessage":"secret-ticket", "data":{"Games":[]}}),
            ),
        ]);
        let error = PlayFab::prepare_at(
            &server.url,
            "secret-guid",
            IP,
            8777,
            &super::AtomicBool::new(false),
        )
        .err()
        .expect("failed snapshot must block launch");
        assert!(!format!("{error:#}").contains("secret"));
        server.receive();
        server.receive();
        assert!(
            server
                .receive()
                .line
                .starts_with("POST /Client/GetCurrentGames?")
        );
    }

    #[test]
    fn refuses_unhealthy_playfab_before_login() {
        let server = Server::start(vec![(200, json!({"Healthy":false}))]);
        let error = PlayFab::prepare_at(
            &server.url,
            "fixture",
            IP,
            8777,
            &super::AtomicBool::new(false),
        )
        .err()
        .expect("unhealthy API must block launch");
        assert!(format!("{error:#}").to_lowercase().contains("health"));
    }
}
