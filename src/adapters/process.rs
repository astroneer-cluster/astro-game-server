use std::{
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use super::config::Config;
use anyhow::{Context, Result, bail, ensure};

pub const TICK: Duration = Duration::from_millis(100);

pub fn run(command: &mut Command, timeout: Option<Duration>, stop: &AtomicBool) -> Result<()> {
    ensure!(!stop.load(Ordering::Relaxed), "cancelled");
    let mut child = command.stdin(Stdio::null()).spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "process exited with {status}");
            return Ok(());
        }
        let expired = timeout.is_some_and(|limit| started.elapsed() >= limit);
        if expired || stop.load(Ordering::Relaxed) {
            let _ = child.kill();
            child.wait()?;
            bail!(if expired { "timeout" } else { "cancelled" });
        }
        thread::sleep(TICK);
    }
}

pub struct Wine {
    wine: PathBuf,
    wrapper: Option<PathBuf>,
    prefix: PathBuf,
    game: PathBuf,
    _prefix_lock: std::fs::File,
    cleanup: bool,
}

fn executable(path: &Path) -> Result<PathBuf> {
    if path.components().count() > 1 {
        Ok(std::path::absolute(path)?)
    } else {
        Ok(path.to_owned())
    }
}

impl Wine {
    pub fn reserve(config: &Config) -> Result<Self> {
        let prefix = std::path::absolute(&config.wine_prefix_path)?;
        std::fs::create_dir_all(&prefix).context("create Wine prefix")?;
        let lock = std::fs::File::options()
            .create(true)
            .append(true)
            .open(prefix.join(".astro-game-launcher.lock"))?;
        lock.try_lock().context("lock Wine prefix")?;
        let wine = if config.override_wine_path.as_os_str().is_empty() {
            if Path::new("/opt/wine/bin/wine").is_file() {
                "/opt/wine/bin/wine".into()
            } else {
                "wine".into()
            }
        } else {
            executable(&config.override_wine_path)?
        };
        let wrapper = if !config.wrapper_path.as_os_str().is_empty() {
            Some(executable(&config.wrapper_path)?)
        } else if cfg!(target_arch = "aarch64") && wine == Path::new("/opt/wine/bin/wine") {
            Some("/usr/local/bin/box64".into())
        } else {
            None
        };
        Ok(Self {
            wine,
            wrapper,
            prefix,
            game: config.astro_server_path.clone(),
            _prefix_lock: lock,
            cleanup: false,
        })
    }

    fn command(&self, program: &Path) -> Command {
        let mut command = if let Some(wrapper) = &self.wrapper {
            let mut cmd = Command::new(wrapper);
            cmd.arg(program);
            cmd
        } else {
            Command::new(program)
        };
        command
            .current_dir(&self.game)
            .env_remove("DISPLAY")
            .env("WINEPREFIX", &self.prefix)
            .env("WINEDEBUG", "-all")
            .stdin(Stdio::null());
        command
    }

    pub fn boot(&mut self, timeout: u64, stop: &AtomicBool) -> Result<()> {
        ensure!(!stop.load(Ordering::Relaxed), "cancelled");
        self.cleanup = true;
        let mut command = self.command(&self.wine);
        run(
            command.arg("wineboot"),
            Some(Duration::from_secs(timeout)),
            stop,
        )
        .context("wineboot")
    }

    pub fn finish(&mut self) {
        self.cleanup = false;
    }

    pub fn start(&self) -> Result<Game> {
        let child = self
            .command(&self.wine)
            .arg(self.game.join("AstroServer.exe"))
            .arg("-log")
            .spawn()
            .context("start game under Wine")?;
        Ok(Game { child })
    }
}

pub struct Game {
    child: Child,
}

impl Game {
    pub fn status(&mut self) -> Result<Option<ExitStatus>> {
        Ok(self.child.try_wait()?)
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(Some(_))) {
            return;
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Wineboot can leave prefix processes behind even before a game has
// spawned. Keep cleanup armed through every early return from startup.
impl Drop for Wine {
    fn drop(&mut self) {
        if !self.cleanup {
            return;
        }
        let mut server = self.command(&self.wine.with_file_name("wineserver"));
        let _ = run(
            server.args(["-k", "-w"]),
            Some(Duration::from_secs(4)),
            &AtomicBool::new(false),
        );
    }
}
