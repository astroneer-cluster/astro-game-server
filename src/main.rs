use anyhow::Result;
use clap::{Args, CommandFactory, Parser, Subcommand};
use std::{net::Ipv4Addr, path::PathBuf};

use astro_game_server::{Operation, Options, configure, launch, validate_prepared_build};

#[derive(Parser)]
#[command(version, about = "Run an Astroneer dedicated server under Wine")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    #[command(flatten)]
    paths: Paths,
}

#[derive(Args)]
struct Paths {
    #[arg(
        short = 'c',
        long = "config_path",
        alias = "config-path",
        default_value = "launcher.toml",
        global = true
    )]
    config: PathBuf,
    #[arg(short = 'p', long = "astro_path", alias = "astro-path", global = true)]
    game: Option<PathBuf>,
    #[arg(
        short = 'd',
        long = "depotdl_exec",
        alias = "depotdl-exec",
        default_value = "libs/depotdownloader",
        global = true
    )]
    depot: PathBuf,
    #[arg(short = 'l', long = "log_debug", alias = "log-debug", global = true)]
    debug: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Print the version of a prepared build without modifying it.
    Preflight { install_dir: PathBuf },
    /// Set the advertised endpoint in the saved game configuration.
    Configure {
        #[arg(long)]
        config_dir: PathBuf,
        #[arg(long)]
        public_ip: Ipv4Addr,
        #[arg(long)]
        public_port: u16,
        #[arg(long)]
        initialize_rcon: bool,
    },
    /// Generate launcher.toml if absent, otherwise validate it.
    Genconfig,
    /// Install or validate Steam app 728470.
    Install,
    /// Check for an update and install it if needed.
    Update,
    /// Start according to launcher.toml (prepared builds use AutoUpdateServer=false).
    Start,
    /// Install a missing build and start it, retaining installed builds by default.
    Serve,
}

fn main() -> Result<()> {
    let Cli { command, paths } = Cli::parse();
    let operation = match command {
        None => {
            Cli::command().print_help()?;
            return Ok(());
        }
        Some(Command::Preflight { install_dir }) => {
            println!("{}", validate_prepared_build(&install_dir)?);
            return Ok(());
        }
        Some(Command::Configure {
            config_dir,
            public_ip,
            public_port,
            initialize_rcon,
        }) => return configure(&config_dir, public_ip, public_port, initialize_rcon),
        Some(Command::Genconfig) => Operation::Generate,
        Some(Command::Install) => Operation::Install,
        Some(Command::Update) => Operation::Update,
        Some(Command::Start) => Operation::Start,
        Some(Command::Serve) => Operation::Serve,
    };
    launch(
        operation,
        Options {
            config: paths.config,
            game: paths.game,
            depot: paths.depot,
            debug: paths.debug,
        },
    )
}
