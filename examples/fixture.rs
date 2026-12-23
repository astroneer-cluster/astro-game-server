//! Disposable TLS and game peers for the isolated image smoke test.
use anyhow::{Context, Result, ensure};
use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
};
use serde_json::json;
use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, UdpSocket},
    path::Path,
    sync::Arc,
};

fn main() -> Result<()> {
    match env::args().nth(1).as_deref() {
        Some("playfab") => playfab(),
        Some("wineboot") => Ok(()),
        Some(path)
            if path.ends_with("/AstroServer.exe")
                && env::args().nth(2).as_deref() == Some("-log") =>
        {
            game()
        }
        _ => anyhow::bail!("invalid fixture command"),
    }
}

fn playfab() -> Result<()> {
    let config = Arc::new(
        ServerConfig::builder_with_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(fs::read("/fixture/cert.der")?)],
                PrivatePkcs8KeyDer::from(fs::read("/fixture/key.der")?).into(),
            )?,
    );
    let listener = TcpListener::bind("127.0.0.1:443")?;
    fs::write("/tmp/ready", b"1")?;
    let mut snapshot = true;
    for stream in listener.incoming() {
        let connection = ServerConnection::new(config.clone())?;
        let mut reader = BufReader::new(StreamOwned::new(connection, stream?));
        let mut first = String::new();
        reader.read_line(&mut first)?;
        let mut size = 0;
        for header in reader.by_ref().lines() {
            let line = header?;
            if line.is_empty() {
                break;
            }
            if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length: ") {
                size = n.parse()?;
            }
        }
        let mut body = vec![0; size];
        reader.read_exact(&mut body)?;
        let response = if first.starts_with("GET /healthstatus ") {
            json!({"Healthy":true})
        } else if first.starts_with("POST /Client/LoginWithCustomID?") {
            json!({"status":"OK","code":200,"data":{"SessionTicket":"fixture"}})
        } else {
            ensure!(first.starts_with("POST /Client/GetCurrentGames?"));
            let request: serde_json::Value = serde_json::from_slice(&body)?;
            let id = &request["TagFilter"]["Includes"][0]["Data"]["gameId"];
            ensure!(id == &format!("192.0.2.3:{}", env::var("FIXTURE_PORT")?));
            let games = if snapshot {
                snapshot = false;
                json!([])
            } else {
                json!([{"LobbyID":"new","Tags":{"gameId":id}}])
            };
            json!({"status":"OK","code":200,"data":{"Games":games}})
        }
        .to_string();
        let mut stream = reader.into_inner();
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
            response.len(),
            response
        )?;
        stream.flush()?;
    }
    Ok(())
}

fn game() -> Result<()> {
    let saved = Path::new("Astro/Saved");
    let dir = saved.join("Config/WindowsServer");
    let port = env::var("FIXTURE_PORT")?;
    ensure!(
        fs::read_to_string(dir.join("Engine.ini"))?
            .lines()
            .any(|line| line == format!("Port={port}"))
    );
    let _udp = UdpSocket::bind(format!("0.0.0.0:{port}"))?;
    let ini = fs::read_to_string(dir.join("AstroServerSettings.ini"))?;
    let password = ini
        .lines()
        .find_map(|l| l.strip_prefix("ConsolePassword="))
        .context("missing password")?;
    ensure!(!password.is_empty());
    fs::create_dir_all(saved.join("SaveGames"))?;
    let world = saved.join("SaveGames/fixture.savegame");
    if world.exists() {
        ensure!(fs::read_to_string(&world)? == "saved");
        println!("fixture restored");
    }
    let listener = TcpListener::bind("127.0.0.1:1234")?;
    println!("fixture running");
    for stream in listener.incoming() {
        let mut stream = stream?;
        let mut lines = BufReader::new(stream.try_clone()?).lines();
        ensure!(lines.next().transpose()?.as_deref() == Some(password));
        for line in lines {
            match line?.as_str() {
                "DSServerShutdown" => {
                    fs::write(world, "saved")?;
                    println!("fixture saved");
                    return Ok(());
                }
                "DSListPlayers" => writeln!(stream, "{}", json!({"playerInfo":[]}))?,
                "DSListGames" => writeln!(
                    stream,
                    "{}",
                    json!({"activeSaveName":"SAVE_1","gameList":[]})
                )?,
                _ => break,
            }
        }
    }
    Ok(())
}
