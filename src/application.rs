use std::{
    env,
    fs::{self, File},
    io::{self, BufRead, Write},
    net::{Ipv4Addr, TcpListener, UdpSocket},
    path::PathBuf,
    sync::mpsc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use signal_hook::{
    consts::{SIGINT, SIGTERM},
    flag,
};

use crate::adapters::{
    config::Config,
    ini, network,
    notify::Reporter,
    process::{Game, TICK, Wine},
    rcon::Rcon,
    steam::{self, Mode},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Generate,
    Install,
    Update,
    Start,
    Serve,
}

pub struct Options {
    pub config: PathBuf,
    pub game: Option<PathBuf>,
    pub depot: PathBuf,
    pub debug: bool,
}

pub fn launch(operation: Operation, options: Options) -> Result<()> {
    let mut config = Config::load(
        &options.config,
        operation == Operation::Serve,
        operation == Operation::Generate,
    )
    .with_context(|| format!("load {}", options.config.display()))?;
    if operation == Operation::Generate {
        return Ok(());
    }
    config.log_debug_messages |= options.debug;
    config.astro_server_path =
        std::path::absolute(options.game.unwrap_or(config.astro_server_path))?;
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [SIGINT, SIGTERM] {
        flag::register(signal, stop.clone())?;
    }
    let mode = match operation {
        Operation::Install => Mode::Install,
        Operation::Update => Mode::Update,
        Operation::Serve | Operation::Start if config.auto_update_server => Mode::Automatic,
        Operation::Serve => Mode::Managed,
        _ => Mode::Prepared,
    };
    let dir = &config.astro_server_path;
    let prepare = || {
        steam::prepare(
            dir,
            mode,
            || steam::download(&options.depot, dir, &stop),
            steam::latest_version,
        )
    };
    if matches!(mode, Mode::Install | Mode::Update) {
        println!("Astroneer dedicated server {}", prepare()?);
        return Ok(());
    }
    // Invalid prepared builds must fail without even creating a prefix.
    // Other start modes may update Steam files, so reserve before preparing.
    let (mut wine, version) = if matches!(mode, Mode::Prepared) {
        let version = prepare()?;
        (Wine::reserve(&config)?, version)
    } else {
        let wine = Wine::reserve(&config)?;
        (wine, prepare()?)
    };
    println!("Astroneer dedicated server {version}");
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let ip = match variable("ASTRO_PUBLIC_IP")?.as_deref() {
        Some(value) => Some(
            value
                .parse::<Ipv4Addr>()
                .context("invalid ASTRO_PUBLIC_IP")?,
        ),
        None if config.overwrite_public_ip => Some(network::public_ip()?),
        None => None,
    };
    let port = variable("ASTRO_PORT")?
        .map(|v| v.parse())
        .transpose()
        .context("invalid ASTRO_PORT")?;
    let settings = ini::initialize(
        &dir.join("Astro/Saved/Config/WindowsServer"),
        ip,
        port,
        config.disable_encryption,
        network::public_ip,
    )?;
    wine.boot(config.wine_boot_timeout, &stop)?;
    supervise(config, wine, settings, version, &stop)
}

fn variable(name: &str) -> Result<Option<String>> {
    match env::var(name) {
        Ok(value) => Ok((!value.is_empty()).then_some(value)),
        Err(env::VarError::NotPresent) => Ok(None),
        Err(_) => anyhow::bail!("invalid {name}"),
    }
}

fn supervise(
    config: Config,
    mut wine: Wine,
    settings: ini::GameSettings,
    version: String,
    stop: &AtomicBool,
) -> Result<()> {
    let ini::GameSettings {
        ip,
        port,
        guid,
        console_port,
        password,
    } = settings;
    UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))
        .with_context(|| format!("bind game UDP {port}"))?;
    TcpListener::bind((Ipv4Addr::LOCALHOST, console_port))
        .with_context(|| format!("bind RCON TCP {console_port}"))?;
    if config.check_network {
        network::check(ip, port, console_port);
    }
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }

    let reporter = Reporter::new(config.notifications, config.status, &version)?;
    let mut runtime = Runtime {
        reporter,
        log: open_log(&config.log_path)?,
        debug: config.log_debug_messages,
        rcon: Rcon::new(console_port, password),
        registration_interval: Duration::from_secs(config.playfab_api_interval),
        status_interval: Duration::from_secs_f64(config.server_status_interval),
    };
    runtime.log(&format!("Starting Astroneer {version} on {ip}:{port}"));
    let session = network::PlayFab::prepare(&guid, ip, port, stop)?;
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mut game = wine.start()?;
    let result = runtime.monitor(&mut game, stop, &session);
    if result.is_ok() {
        wine.finish();
    } else {
        runtime.event("crash", "Dedicated server exited unexpectedly");
    }
    result
}

fn open_log(directory: &std::path::Path) -> Result<File> {
    fs::create_dir_all(directory)
        .with_context(|| format!("create log directory {}", directory.display()))?;
    File::options()
        .create(true)
        .append(true)
        .open(directory.join("launcher.log"))
        .context("open launcher.log")
}

fn console() -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::sync_channel(16);
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

struct Runtime {
    reporter: Reporter,
    log: File,
    debug: bool,
    rcon: Rcon,
    registration_interval: Duration,
    status_interval: Duration,
}

impl Runtime {
    fn log(&mut self, text: &str) {
        println!("{text}");
        let _ = writeln!(self.log, "{text}");
    }

    fn event(&mut self, name: &str, message: &str) {
        self.log(message);
        self.reporter.event(name, message);
    }

    fn monitor(
        &mut self,
        game: &mut Game,
        stop: &AtomicBool,
        session: &network::PlayFab,
    ) -> Result<()> {
        let input = console();
        let mut registered = false;
        // Ignore short-lived stale lobby data while the game process initializes.
        let mut next = Instant::now() + Duration::from_secs(15);
        let mut retry = self.registration_interval;
        loop {
            if let Some(status) = game.status()? {
                anyhow::bail!("game exited before shutdown with {status}");
            }
            let command = input.try_recv().ok();
            let line = command.as_deref().unwrap_or("").trim();
            if stop.load(Ordering::Relaxed) || line == "shutdown" {
                return self.shutdown(game);
            }
            if !line.is_empty() {
                match self.rcon.execute(line) {
                    Ok(reply) => {
                        println!("{reply}");
                        self.reporter.event("command", "Console command processed");
                    }
                    Err(error) => eprintln!("Console: {error}"),
                }
            }
            if Instant::now() >= next {
                if registered {
                    self.poll();
                    next = Instant::now() + self.status_interval;
                } else {
                    match session.registered() {
                        Ok(true) => {
                            registered = true;
                            self.event("registered", "PlayFab registered a new lobby");
                            self.event("start", "Dedicated Server ready");
                            continue;
                        }
                        Ok(false) => retry = self.registration_interval,
                        Err(error) => {
                            if self.debug {
                                eprintln!("Registration pending: {error}")
                            }
                            retry = (retry + Duration::from_secs(1))
                                .min(self.registration_interval.max(Duration::from_secs(30)));
                        }
                    }
                    next = Instant::now() + retry;
                }
            }
            thread::sleep(TICK);
        }
    }

    fn poll(&mut self) {
        match self.rcon.poll() {
            Ok(events) => {
                for (name, message) in events {
                    self.event(name, &message);
                }
            }
            Err(error) if self.debug => eprintln!("RCON poll: {error}"),
            Err(_) => {}
        }
    }

    fn shutdown(&mut self, game: &mut Game) -> Result<()> {
        // Reserve time within the 120 second grace period for a pending request,
        // Wine cleanup and bounded notification delivery.
        let deadline = Instant::now() + Duration::from_secs(100);
        let mut sent = false;
        self.event("shutdown", "Requesting graceful shutdown");
        loop {
            if let Some(status) = game.status()? {
                anyhow::ensure!(status.success(), "game shutdown failed with {status}");
                self.log("Dedicated server stopped");
                return Ok(());
            }
            anyhow::ensure!(Instant::now() < deadline, "graceful shutdown timeout");
            if !sent {
                sent = self.rcon.shutdown().is_ok();
            }
            thread::sleep(Duration::from_millis(250));
        }
    }
}
