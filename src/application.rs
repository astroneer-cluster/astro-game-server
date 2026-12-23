use std::{
    env,
    net::Ipv4Addr,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context, Result};
use signal_hook::{
    consts::{SIGINT, SIGTERM},
    flag,
};

use crate::adapters::{
    config::Config,
    ini, network,
    process::Wine,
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
    let version = steam::prepare(
        dir,
        mode,
        || steam::download(&options.depot, dir, &stop),
        steam::latest_version,
    )?;
    println!("Astroneer dedicated server {version}");
    if stop.load(Ordering::Relaxed) || matches!(mode, Mode::Install | Mode::Update) {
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
    let wine = Wine::new(&config)?;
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
    _config: Config,
    _wine: Wine,
    _settings: ini::GameSettings,
    _version: String,
    _stop: &AtomicBool,
) -> Result<()> {
    todo!()
}
