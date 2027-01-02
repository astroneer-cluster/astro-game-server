use super::{DOWNLOAD_MARKER, process, validate_files, validate_prepared_build};
use anyhow::{Context, Result, ensure};
use std::{fs, path::Path, process::Command, sync::atomic::AtomicBool, time::Duration};

#[derive(Clone, Copy)]
pub enum Mode {
    Prepared,
    Managed,
    Automatic,
    Install,
    Update,
}

pub fn download(tool: &Path, dir: &Path, stop: &AtomicBool) -> Result<()> {
    let mut command = Command::new(tool);
    command
        .args(["-app", "728470", "-os", "windows", "-dir"])
        .arg(dir)
        .arg("-validate");
    process::run(&mut command, None, stop).context("Steam DepotDownloader")
}

pub fn latest_version() -> Result<String> {
    let response = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()?
        .get("https://astroservercheck.joejoetv.de/api/stats")
        .send()?
        .error_for_status()?
        .json::<serde_json::Value>()?;
    Ok(response["stats"]["latestVersion"]
        .as_str()
        .context("missing latestVersion")?
        .to_owned())
}

fn components(version: &str) -> Result<Vec<u64>> {
    let mut parts = version
        .split('.')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()?;
    ensure!(parts.len() >= 2, "invalid version");
    while parts.last() == Some(&0) {
        parts.pop();
    }
    Ok(parts)
}

pub fn prepare(
    dir: &Path,
    mode: Mode,
    download: impl FnOnce() -> Result<()>,
    latest: impl FnOnce() -> Result<String>,
) -> Result<String> {
    let installed = validate_prepared_build(dir);
    match (mode, &installed) {
        (Mode::Prepared, _) | (Mode::Managed, Ok(_)) => return Ok(installed?),
        (Mode::Automatic | Mode::Update, Ok(local)) => {
            if let (Ok(current), Ok(new)) =
                (components(local), latest().and_then(|v| components(&v)))
                && current >= new
            {
                return Ok(installed?);
            }
        }
        _ => {}
    }
    // DepotDownloader writes directly into the mounted build. A failed write may
    // leave the old version file and a nonempty executable from a different build.
    fs::create_dir_all(dir)?;
    let directory = fs::File::open(dir)?;
    directory
        .try_lock()
        .context("lock Steam build for download")?;
    let marker = dir.join(DOWNLOAD_MARKER);
    match fs::File::create_new(&marker) {
        Ok(file) => file.sync_all()?,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            ensure!(
                fs::symlink_metadata(&marker)?.is_file(),
                "invalid Steam download marker"
            );
        }
        Err(error) => return Err(error.into()),
    }
    directory.sync_all()?;
    download()?;
    let version =
        validate_files(dir).context("Steam did not produce a complete dedicated server build")?;
    fs::remove_file(marker)?;
    directory.sync_all()?;
    Ok(version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::bail;
    use std::fs;

    #[test]
    fn offline_and_current_builds_skip_download() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("AstroServer.exe"), "game").unwrap();
        fs::write(dir.join("build.version"), "1.10.0-DS-SHP").unwrap();
        for mode in [Mode::Prepared, Mode::Managed] {
            assert_eq!(
                prepare(dir, mode, || panic!("download"), || panic!("lookup")).unwrap(),
                "1.10.0"
            );
        }
        for version in ["1.9.0", "1.10", "1.10.0.0"] {
            assert_eq!(
                prepare(
                    dir,
                    Mode::Automatic,
                    || panic!("download"),
                    || Ok(version.into())
                )
                .unwrap(),
                "1.10.0"
            );
        }
        let updated = prepare(
            dir,
            Mode::Automatic,
            || {
                fs::write(dir.join("build.version"), "1.11.0")?;
                Ok(())
            },
            || Ok("1.11.0".into()),
        )
        .unwrap();
        assert_eq!(updated, "1.11.0");
    }

    #[test]
    fn partial_refresh_cannot_run_or_pass_offline_validation_after_restart() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("AstroServer.exe"), "old binary").unwrap();
        fs::write(dir.join("build.version"), "1.10.0").unwrap();
        let saved = dir.join("Astro/Saved/SaveGames");
        fs::create_dir_all(&saved).unwrap();
        fs::write(saved.join("world"), "progress").unwrap();
        let refresh = prepare(
            dir,
            Mode::Automatic,
            || {
                fs::write(dir.join("AstroServer.exe"), "partial")?;
                bail!("cancelled")
            },
            || Ok("1.11.0".into()),
        );
        assert!(refresh.is_err());
        assert!(validate_prepared_build(dir).is_err());
        assert!(prepare(dir, Mode::Prepared, || panic!(), || panic!()).is_err());
        let version = prepare(
            dir,
            Mode::Managed,
            || {
                fs::write(dir.join("AstroServer.exe"), "complete")?;
                fs::write(dir.join("build.version"), "1.11.0")?;
                Ok(())
            },
            || panic!(),
        )
        .unwrap();
        assert_eq!(version, "1.11.0");
        assert_eq!(validate_prepared_build(dir).unwrap(), version);
        assert_eq!(fs::read_to_string(saved.join("world")).unwrap(), "progress");
    }

    #[test]
    fn interrupted_download_requires_a_successful_retry() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("AstroServer.exe"), "game").unwrap();
        fs::write(dir.join("build.version"), "1.10.0").unwrap();
        let offline = || bail!("unavailable");
        assert!(prepare(dir, Mode::Update, || bail!("failed"), offline).is_err());
        assert!(prepare(dir, Mode::Automatic, || bail!("failed"), offline).is_err());
        assert!(validate_prepared_build(dir).is_err());
        assert!(
            prepare(
                dir,
                Mode::Automatic,
                || {
                    fs::write(dir.join("AstroServer.exe"), "")?;
                    bail!("incomplete")
                },
                offline
            )
            .is_err()
        );
    }
}
