use std::{fs, path::Path, process::Command};

use tempfile::tempdir;

const SERVER: &str = "AstroServerSettings.ini";
const SECTION: &str = "[/Script/Astro.AstroServerSettings]";

fn configure(dir: &Path, ip: &str, port: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_astro-game-launcher"));
    command.args(["configure", "--config-dir"]).arg(dir).args([
        "--public-ip",
        ip,
        "--public-port",
        port,
    ]);
    command
}

fn apply(dir: &Path, rcon: bool) {
    let mut command = configure(dir, "192.0.2.55", "35769");
    if rcon {
        command.arg("--initialize-rcon");
    }
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
}

#[test]
fn creates_only_endpoint_settings_without_rcon_flag() {
    let temp = tempdir().unwrap();
    let dir = temp.path().join("Saved volume/Config/WindowsServer");
    apply(&dir, false);
    assert_eq!(
        fs::read_to_string(dir.join("Engine.ini")).unwrap(),
        "[URL]\nPort=35769\n"
    );
    assert_eq!(
        fs::read_to_string(dir.join(SERVER)).unwrap(),
        format!("{SECTION}\nPublicIP=192.0.2.55\n")
    );
}

#[test]
fn generates_a_persistent_private_password_for_an_empty_value() {
    let temp = tempdir().unwrap();
    let file = temp.path().join(SERVER);
    fs::write(&file, format!("{SECTION}\nConsolePassword= \t")).unwrap();
    apply(temp.path(), true);
    let first = fs::read_to_string(&file).unwrap();
    let password = first
        .lines()
        .find_map(|line| line.strip_prefix("ConsolePassword="))
        .unwrap();
    assert_eq!(password.len(), 48);
    assert!(password.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert!(first.contains("\nConsolePort=1234\n"));
    apply(temp.path(), true);
    assert!(first == fs::read_to_string(file).unwrap());
}

#[test]
fn preserves_players_credentials_unknown_settings_and_utf8_bom() {
    let temp = tempdir().unwrap();
    let file = temp.path().join(SERVER);
    let original = format!(
        "\u{feff}[Other]\nPublicIP=192.0.2.1\n{SECTION} ; game\n\
         PlayerProperties=(Name=하늘)\nPlayerProperties=(Name=Max)\n\
         ServerPassword=fixture\nConsolePassword = keep=me\n\
         ActiveSaveFileDescriptiveName=SAVE_3\nCustom=1\n"
    );
    fs::write(&file, format!("{original}ConsolePort=4567\npublicip = old")).unwrap();
    apply(temp.path(), true);
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        format!("{original}ConsolePort=1234\nPublicIP=192.0.2.55")
    );
}

#[test]
fn preserves_utf16_byte_order_and_crlf_across_duplicate_keys_and_sections() {
    let temp = tempdir().unwrap();
    let file = temp.path().join("Engine.ini");
    for encode in [u16::to_le_bytes, u16::to_be_bytes] {
        let utf16 = |text: &str| text.encode_utf16().flat_map(encode).collect::<Vec<_>>();
        let before = "\u{feff}[url] # 🚀\r\n Port = 1\r\nPort=2\r\n[Other]\r\nPort=3\r\n[URL]";
        let after = "\u{feff}[url] # 🚀\r\n Port=35769\r\nPort=35769\r\n[Other]\r\nPort=3\r\n[URL]\r\nPort=35769\r\n";
        fs::write(&file, utf16(before)).unwrap();
        apply(temp.path(), false);
        assert_eq!(fs::read(&file).unwrap(), utf16(after));
    }
}

#[test]
fn rejects_invalid_endpoints_before_creating_config() {
    let temp = tempdir().unwrap();
    let dir = temp.path().join("Config");
    for (ip, port) in [
        ("0.0.0.0", "1"),
        ("224.0.0.1", "8777"),
        ("255.255.255.255", "8777"),
        ("::1", "8777"),
        ("192.0.2.55", "0"),
        ("192.0.2.55", "65536"),
    ] {
        let output = configure(&dir, ip, port).output().unwrap();
        assert!(!output.status.success());
        assert!(!dir.exists());
    }
}

#[test]
fn invalid_second_file_leaves_both_originals_intact() {
    let temp = tempdir().unwrap();
    let engine = temp.path().join("Engine.ini");
    let server = temp.path().join(SERVER);
    fs::write(&engine, "[URL]\nPort=8777\n").unwrap();
    for invalid in [
        b"ConsolePassword=fixture\xff".as_slice(),
        b"\xff\xfeA",
        b"\xfe\xff\xd8\0",
    ] {
        fs::write(&server, invalid).unwrap();
        let output = configure(temp.path(), "192.0.2.55", "35769")
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("fixture"));
        assert_eq!(fs::read(&engine).unwrap(), b"[URL]\nPort=8777\n");
        assert_eq!(fs::read(&server).unwrap(), invalid);
    }
}

#[cfg(unix)]
#[test]
fn replaces_changed_files_atomically_retaining_modes_and_skips_unchanged_files() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let temp = tempdir().unwrap();
    let file = temp.path().join(SERVER);
    let old = temp.path().join("old");
    fs::write(&file, "[Other]\nKeep=1").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    fs::hard_link(&file, &old).unwrap();
    apply(temp.path(), true);
    assert_eq!(fs::read_to_string(old).unwrap(), "[Other]\nKeep=1");
    let updated = file.metadata().unwrap();
    assert_eq!(updated.mode() & 0o777, 0o640);
    let engine = temp.path().join("Engine.ini");
    assert_eq!(engine.metadata().unwrap().mode() & 0o777, 0o660);
    apply(temp.path(), true);
    assert_eq!(file.metadata().unwrap().ino(), updated.ino());
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 3);
}

#[cfg(unix)]
#[test]
fn rejects_symlinks_and_non_regular_files_without_writing_either_ini() {
    use std::os::unix::fs::symlink;

    let temp = tempdir().unwrap();
    let dir = temp.path().join("WindowsServer");
    fs::create_dir(&dir).unwrap();
    let link = temp.path().join("link");
    symlink(&dir, &link).unwrap();
    let rejected = |path: &Path| {
        let output = configure(path, "192.0.2.55", "35769").output().unwrap();
        assert!(!output.status.success());
        assert!(!dir.join("Engine.ini").exists());
    };
    rejected(&link);
    rejected(&link.join("nested"));
    assert!(!dir.join("nested").exists());
    let server = dir.join(SERVER);
    symlink(temp.path().join("missing"), &server).unwrap();
    rejected(&dir);
    fs::remove_file(&server).unwrap();
    fs::create_dir(&server).unwrap();
    rejected(&dir);
}

#[cfg(unix)]
#[test]
fn cluster_init_allows_group_writes_under_a_restrictive_umask() {
    use std::os::unix::fs::PermissionsExt;
    let temp = tempdir().unwrap();
    let dir = temp.path().join("Config/WindowsServer");
    let output = Command::new("sh")
        .args([
            "-c",
            "umask 027; exec \"$@\"",
            "sh",
            env!("CARGO_BIN_EXE_astro-game-launcher"),
            "configure",
            "--config-dir",
        ])
        .arg(&dir)
        .args([
            "--public-ip",
            "192.0.2.55",
            "--public-port",
            "8777",
            "--initialize-rcon",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    for path in [dir.as_path(), dir.parent().unwrap()] {
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o770);
    }
}

#[test]
fn retains_legacy_windows_server_names_without_transcoding() {
    for name in [b"Caf\xe9".as_slice(), b"\xc7\xd1\xb1\xdb"] {
        let temp = tempdir().unwrap();
        let file = temp.path().join(SERVER);
        let original = [
            SECTION.as_bytes(),
            b"\r\nServerName=",
            name,
            b"\r\nPublicIP=192.0.2.1\r\n",
        ]
        .concat();
        fs::write(&file, original).unwrap();
        apply(temp.path(), false);
        assert_eq!(
            fs::read(file).unwrap(),
            [
                SECTION.as_bytes(),
                b"\r\nServerName=",
                name,
                b"\r\nPublicIP=192.0.2.55\r\n"
            ]
            .concat()
        );
    }
}
