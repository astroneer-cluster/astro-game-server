use std::{env, ffi::OsStr, path::Path, process::ExitCode};

const USAGE: &str = "Usage: astro-game-launcher preflight <install-dir>";

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    match (args.next().as_deref(), args.next(), args.next()) {
        (None, None, None) => help(),
        (Some(flag), None, None) if flag == OsStr::new("--help") || flag == OsStr::new("-h") => {
            help()
        }
        (Some(command), Some(directory), None) if command == OsStr::new("preflight") => {
            match astro_game_server::validate_prepared_build(Path::new(&directory)) {
                Ok(version) => {
                    println!("{version}");
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("astro-game-launcher: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn help() -> ExitCode {
    println!("{USAGE}");
    ExitCode::SUCCESS
}
