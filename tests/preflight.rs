use std::{
    env, fs,
    io::ErrorKind,
    path::PathBuf,
    process::{self, Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        loop {
            let id = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
            let directory = env::temp_dir().join(format!("astro preflight {} {id}", process::id()));
            match fs::create_dir(&directory) {
                Ok(()) => return Self(directory),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!(
                    "could not create fixture at {}: {error}",
                    directory.display()
                ),
            }
        }
    }

    fn build(&self, executable: &[u8], version: &[u8]) {
        fs::write(self.0.join("AstroServer.exe"), executable).unwrap();
        fs::write(self.0.join("build.version"), version).unwrap();
    }

    fn preflight(&self) -> Output {
        launcher().arg("preflight").arg(&self.0).output().unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn launcher() -> Command {
    Command::new(env!("CARGO_BIN_EXE_astro-game-launcher"))
}

fn assert_build_error(output: Output, filename: &str) {
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    assert!(diagnostic.contains(filename), "{diagnostic}");
}

#[test]
fn reports_prepared_steam_version_and_leaves_build_unchanged() {
    let fixture = Fixture::new();
    let executable = b"fixture executable";
    let version = b"\xef\xbb\xbf1.47.12.0-DS-SHP\r\n";
    fixture.build(executable, version);

    let output = fixture.preflight();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(output.stdout, b"1.47.12.0\n");
    assert!(output.stderr.is_empty());
    assert_eq!(
        fs::read(fixture.0.join("AstroServer.exe")).unwrap(),
        executable
    );
    assert_eq!(fs::read(fixture.0.join("build.version")).unwrap(), version);
    assert_eq!(fs::read_dir(&fixture.0).unwrap().count(), 2);
}

#[test]
fn rejects_missing_empty_and_non_regular_executables() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("build.version"), b"1.47.12.0\n").unwrap();
    assert_build_error(fixture.preflight(), "AstroServer.exe");
    fixture.build(b"", b"1.47.12.0\n");
    assert_build_error(fixture.preflight(), "AstroServer.exe");
    fs::remove_file(fixture.0.join("AstroServer.exe")).unwrap();
    fs::create_dir(fixture.0.join("AstroServer.exe")).unwrap();
    assert_build_error(fixture.preflight(), "AstroServer.exe");
}

#[test]
fn rejects_missing_and_non_regular_version_metadata() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("AstroServer.exe"), b"fixture").unwrap();
    assert_build_error(fixture.preflight(), "build.version");
    fs::create_dir(fixture.0.join("build.version")).unwrap();
    assert_build_error(fixture.preflight(), "build.version");
}

#[test]
fn rejects_malformed_version_and_invalid_utf8() {
    let fixture = Fixture::new();
    for invalid in [b"1.47.12.0beta\n".as_slice(), b"\xff\n", b"1\n", b""] {
        fixture.build(b"fixture", invalid);
        assert_build_error(fixture.preflight(), "build.version");
    }
}

#[test]
fn rejects_oversized_first_version_line() {
    let fixture = Fixture::new();
    let mut metadata = b"1.47.12.0-".to_vec();
    metadata.extend(std::iter::repeat_n(b'x', 4096));
    metadata.push(b'\n');
    fixture.build(b"fixture", &metadata);
    assert_build_error(fixture.preflight(), "build.version");
}

#[test]
fn version_line_limit_excludes_the_line_end() {
    let fixture = Fixture::new();
    for ending in [b"".as_slice(), b"\n", b"\r\n"] {
        let mut metadata = b"1.47.12.0-".to_vec();
        metadata.resize(4096, b'x');
        metadata.extend_from_slice(ending);
        fixture.build(b"fixture", &metadata);

        let output = fixture.preflight();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"1.47.12.0\n");
    }
}

#[test]
fn displays_help_and_reports_usage_errors() {
    let help = launcher().arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("preflight"));
    assert!(help.stderr.is_empty());

    let missing_path = launcher().arg("preflight").output().unwrap();
    assert_eq!(missing_path.status.code(), Some(2));
    assert!(missing_path.stdout.is_empty());
    assert!(String::from_utf8_lossy(&missing_path.stderr).contains("Usage:"));
}
