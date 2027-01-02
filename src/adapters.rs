use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read},
    path::Path,
};

use crate::domain::build_version;

const MAX_VERSION_LINE: usize = 4096;
const DOWNLOAD_MARKER: &str = ".astro-download-in-progress";

/// Validate a local Steam build without modifying it or starting the game.
pub fn validate_prepared_build(directory: &Path) -> io::Result<String> {
    let marker = directory.join(DOWNLOAD_MARKER);
    match fs::symlink_metadata(&marker) {
        Ok(_) => {
            return Err(invalid_artifact(
                &marker,
                "unfinished Steam download, retry update",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(at_path(&marker, error)),
    }
    validate_files(directory)
}

fn validate_files(directory: &Path) -> io::Result<String> {
    let executable = directory.join("AstroServer.exe");
    let metadata = fs::metadata(&executable).map_err(|error| at_path(&executable, error))?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(invalid_artifact(
            &executable,
            "expected a nonempty regular file",
        ));
    }

    let version_path = directory.join("build.version");
    let metadata = fs::metadata(&version_path).map_err(|error| at_path(&version_path, error))?;
    if !metadata.is_file() {
        return Err(invalid_artifact(&version_path, "expected a regular file"));
    }
    let file = File::open(&version_path).map_err(|error| at_path(&version_path, error))?;
    let mut first_line = Vec::new();
    BufReader::new(file)
        .take((MAX_VERSION_LINE + b"\r\n".len() + 1) as u64)
        .read_until(b'\n', &mut first_line)
        .map_err(|error| at_path(&version_path, error))?;
    let line = first_line
        .strip_suffix(b"\r\n")
        .or_else(|| first_line.strip_suffix(b"\n"))
        .unwrap_or(&first_line);
    if line.len() > MAX_VERSION_LINE {
        return Err(invalid_artifact(
            &version_path,
            "first line exceeds 4096 bytes",
        ));
    }

    let text = std::str::from_utf8(line)
        .map_err(|_| invalid_artifact(&version_path, "first line is not UTF-8"))?;
    build_version(text)
        .map(str::to_owned)
        .ok_or_else(|| invalid_artifact(&version_path, "expected a dotted numeric Steam version"))
}

fn at_path(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

fn invalid_artifact(path: &Path, reason: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {reason}", path.display()),
    )
}
pub mod config;
pub mod ini;
pub mod network;
pub mod notify;
pub mod process;
pub mod rcon;
pub mod steam;
