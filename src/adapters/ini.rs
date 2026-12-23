#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::{
    fmt::Write as _,
    fs,
    io::{ErrorKind, Write as _},
    net::Ipv4Addr,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use tempfile::NamedTempFile;

const SERVER: &str = "/Script/Astro.AstroServerSettings";
const DRIVER: &str = "/Script/OnlineSubsystemUtils.IpNetDriver";
const DEFAULTS: &[(&str, &str)] = &[
    ("bLoadAutoSave", "True"),
    ("MaxServerFramerate", "30.000000"),
    ("MaxServerIdleFramerate", "3.000000"),
    ("bWaitForPlayersBeforeShutdown", "False"),
    ("ServerName", "Astroneer Dedicated Server"),
    ("MaximumPlayerCount", "8"),
    ("OwnerName", ""),
    ("OwnerGuid", ""),
    ("PlayerActivityTimeout", "0"),
    ("ServerPassword", ""),
    ("bDisableServerTravel", "False"),
    ("DenyUnlistedPlayers", "False"),
    ("AutoSaveGameInterval", "900"),
    ("BackupSaveGamesInterval", "7200"),
    ("ActiveSaveFileDescriptiveName", "SAVE_1"),
    ("ServerAdvertisedName", ""),
    ("HeartbeatInterval", "55"),
];

pub struct GameSettings {
    pub ip: Ipv4Addr,
    pub port: u16,
    pub guid: String,
    pub console_port: u16,
    pub password: String,
}

pub fn configure(directory: &Path, ip: Ipv4Addr, port: u16, initialize_rcon: bool) -> Result<()> {
    validate_endpoint(ip, port)?;
    let (mut engine, mut server) = open_settings(directory)?;
    engine.set("URL", "Port", &port.to_string());
    server.set(SERVER, "PublicIP", &ip.to_string());
    if initialize_rcon {
        server.set(SERVER, "ConsolePort", "1234");
        server.password()?;
    }
    save_settings(engine, server)
}

pub fn initialize(
    directory: &Path,
    ip: Option<Ipv4Addr>,
    port: Option<u16>,
    disable_encryption: bool,
    lookup: impl FnOnce() -> Result<Ipv4Addr>,
) -> Result<GameSettings> {
    let (mut engine, mut server) = open_settings(directory)?;
    let port = match port {
        Some(port) => port,
        None => engine.port("URL", "Port", 8777)?,
    };
    let console_port = server.port(SERVER, "ConsolePort", 1234)?;
    let ip = match (ip, server.get(SERVER, "PublicIP")) {
        (Some(ip), _) => ip,
        (None, None | Some("")) => lookup().context("lookup game IPv4 address")?,
        (None, Some(value)) => value
            .parse()
            .context("invalid PublicIP in AstroServerSettings.ini")?,
    };
    validate_endpoint(ip, port)?;

    engine.set("URL", "Port", &port.to_string());
    engine.set(
        "SystemSettings",
        "net.AllowEncryption",
        if disable_encryption { "False" } else { "True" },
    );
    engine.default_value(DRIVER, "MaxClientRate", "1000000");
    engine.default_value(DRIVER, "MaxInternetClientRate", "1000000");
    server.set(SERVER, "PublicIP", &ip.to_string());
    server.set(SERVER, "VerbosePlayerProperties", "True");
    server.set(SERVER, "ConsolePort", &console_port.to_string());
    for &(key, value) in DEFAULTS {
        server.default_value(SERVER, key, value);
    }
    let guid = match server.get(SERVER, "ServerGuid") {
        None | Some("") => {
            // The game and PlayFab share a UUID v4 written without separators.
            let mut bytes = [0; 16];
            getrandom::fill(&mut bytes).context("generate server GUID")?;
            bytes[6] = (bytes[6] & 0x0f) | 0x40;
            bytes[8] = (bytes[8] & 0x3f) | 0x80;
            hex(&bytes)
        }
        Some(value) => value.to_owned(),
    };
    server.patch(SERVER, "ServerGuid", &guid, true);
    let password = server.password()?;
    save_settings(engine, server)?;
    Ok(GameSettings {
        ip,
        port,
        guid,
        console_port,
        password,
    })
}

fn validate_endpoint(ip: Ipv4Addr, port: u16) -> Result<()> {
    ensure!(
        !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast(),
        "expected a unicast game IPv4 address"
    );
    ensure!(port != 0, "invalid game UDP port");
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        write!(&mut text, "{byte:02x}").expect("writing to a string");
    }
    text
}

fn open_settings(directory: &Path) -> Result<(Ini, Ini)> {
    for path in directory.ancestors().take(2) {
        ensure!(
            !path.is_symlink(),
            "unsafe settings directory {}",
            path.display()
        );
    }
    #[cfg(unix)]
    let new_dirs: Vec<_> = directory
        .ancestors()
        .take(2)
        .filter(|path| !path.as_os_str().is_empty() && !path.exists())
        .collect();
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    builder.mode(0o770);
    builder
        .recursive(true)
        .create(directory)
        .with_context(|| format!("create settings directory {}", directory.display()))?;
    // The init and game containers can have different UIDs and a common fsGroup.
    // Preserve inherited setgid and leave existing operator permissions alone.
    #[cfg(unix)]
    for path in new_dirs {
        let mode = fs::metadata(path)?.permissions().mode();
        fs::set_permissions(path, fs::Permissions::from_mode((mode & 0o2000) | 0o770))?;
    }
    let engine = Ini::read(directory.join("Engine.ini"))?;
    let server = Ini::read(directory.join("AstroServerSettings.ini"))?;
    Ok((engine, server))
}

// Finish validating, encoding and staging both files before replacing either one.
fn save_settings(engine: Ini, server: Ini) -> Result<()> {
    let staged = [engine.stage()?, server.stage()?];
    for (file, path) in staged.into_iter().flatten() {
        file.persist(&path)
            .with_context(|| format!("replace {}", path.display()))?;
    }
    Ok(())
}

struct Ini {
    path: PathBuf,
    original: Vec<u8>,
    text: String,
    #[cfg(unix)]
    mode: u32,
}

impl Ini {
    fn read(path: PathBuf) -> Result<Self> {
        let metadata = match fs::symlink_metadata(&path) {
            Ok(meta) => {
                ensure!(meta.is_file(), "{} must be a regular file", path.display());
                Some(meta)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error).with_context(|| format!("inspect {}", path.display())),
        };
        let original = if metadata.is_some() {
            fs::read(&path).with_context(|| format!("read {}", path.display()))?
        } else {
            Vec::new()
        };
        let text = decode(&original).with_context(|| format!("decode {}", path.display()))?;
        Ok(Self {
            path,
            original,
            text,
            #[cfg(unix)]
            mode: metadata.map_or(0o660, |meta| meta.permissions().mode() & 0o777),
        })
    }

    fn stage(self) -> Result<Option<(NamedTempFile, PathBuf)>> {
        let bytes = encode(&self.original, &self.text);
        if self.original == bytes {
            return Ok(None);
        }
        let mut file = NamedTempFile::new_in(self.path.parent().expect("INI directory"))
            .with_context(|| format!("stage {}", self.path.display()))?;
        file.write_all(&bytes)
            .with_context(|| format!("write {}", self.path.display()))?;
        #[cfg(unix)]
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(self.mode))
            .with_context(|| format!("set permissions for {}", self.path.display()))?;
        file.as_file()
            .sync_all()
            .with_context(|| format!("sync {}", self.path.display()))?;
        Ok(Some((file, self.path)))
    }

    fn get(&self, section: &str, key: &str) -> Option<&str> {
        let mut inside = false;
        let mut found = None;
        for line in self.text.lines() {
            if let Some(name) = header(line) {
                inside = name.eq_ignore_ascii_case(section);
            } else if inside && let Some(value) = assignment(line, key) {
                found = Some(value);
            }
        }
        found
    }

    fn port(&self, section: &str, key: &str, fallback: u16) -> Result<u16> {
        let Some(value) = self.get(section, key) else {
            return Ok(fallback);
        };
        value
            .parse::<u16>()
            .ok()
            .filter(|&port| port != 0)
            .with_context(|| format!("invalid {key} in {}", self.path.display()))
    }

    fn default_value(&mut self, section: &str, key: &str, value: &str) {
        if self.get(section, key).is_none() {
            self.set(section, key, value);
        }
    }

    fn password(&mut self) -> Result<String> {
        let password = match self.get(SERVER, "ConsolePassword") {
            Some(value) if !value.is_empty() => value.to_owned(),
            _ => {
                let mut bytes = [0; 24];
                getrandom::fill(&mut bytes).context("generate RCON password")?;
                hex(&bytes)
            }
        };
        ensure!(
            !password.chars().any(char::is_control),
            "invalid ConsolePassword"
        );
        ensure!(
            password.is_ascii()
                || self.original.starts_with(&[0xff, 0xfe])
                || self.original.starts_with(&[0xfe, 0xff])
                || std::str::from_utf8(&self.original).is_ok(),
            "non-ASCII legacy RCON credentials require UTF-8 or BOM-marked UTF-16 settings"
        );
        self.patch(SERVER, "ConsolePassword", &password, true);
        Ok(password)
    }

    fn set(&mut self, section: &str, key: &str, value: &str) {
        self.patch(section, key, value, false);
    }

    // Unreal INIs can repeat both sections and keys. Keep the original lines of
    // unrelated entries, including repeated player records and path lists.
    fn patch(&mut self, section: &str, key: &str, value: &str, preserve: bool) {
        let newline = if self.text.contains("\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let mut output = String::with_capacity(self.text.len());
        let mut inside = false;
        let mut seen_section = false;
        let mut seen_key = false;
        let entry = format!("{key}={value}");
        for line in self.text.split_inclusive('\n') {
            if let Some(name) = header(line) {
                if inside && !seen_key {
                    append(&mut output, &entry, newline);
                }
                inside = name.eq_ignore_ascii_case(section);
                seen_section |= inside;
                seen_key = false;
            } else if inside && let Some(old) = assignment(line, key) {
                seen_key = true;
                if !preserve || old.is_empty() {
                    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
                    output.push_str(&line[..indent]);
                    output.push_str(&entry);
                    output.push_str(&line[line.trim_end_matches(['\r', '\n']).len()..]);
                    continue;
                }
            }
            output.push_str(line);
        }
        if !seen_section {
            append(&mut output, &format!("[{section}]"), newline);
        }
        if !seen_section || (inside && !seen_key) {
            append(&mut output, &entry, newline);
        }
        self.text = output;
    }
}

fn append(text: &mut String, line: &str, newline: &str) {
    if !text.is_empty() && !text.ends_with(['\r', '\n']) {
        text.push_str(newline);
    }
    text.push_str(line);
    text.push_str(newline);
}

fn header(line: &str) -> Option<&str> {
    let (name, suffix) = line.trim().strip_prefix('[')?.split_once(']')?;
    let suffix = suffix.trim_start();
    (!name.is_empty()
        && !name.contains('[')
        && (suffix.is_empty() || suffix.starts_with([';', '#'])))
    .then_some(name)
}

fn assignment<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let (name, value) = line.split_once('=')?;
    if !name.trim_matches([' ', '\t']).eq_ignore_ascii_case(key) {
        return None;
    }
    let value = value.trim();
    Some(
        value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .unwrap_or(value),
    )
}

fn decode(bytes: &[u8]) -> Result<String> {
    let endian = match bytes {
        [0xff, 0xfe, ..] => u16::from_le_bytes,
        [0xfe, 0xff, ..] => u16::from_be_bytes,
        [0xef, 0xbb, 0xbf, ..] => return Ok(std::str::from_utf8(&bytes[3..])?.to_owned()),
        _ => {
            if let Ok(text) = std::str::from_utf8(bytes) {
                return Ok(text.to_owned());
            }
            // Windows code pages share the ASCII section/key syntax. Map the
            // other bytes one-to-one, so editing endpoints never guesses an
            // operator's code page or transcodes player names.
            let opaque: String = bytes.iter().copied().map(char::from).collect();
            ensure!(
                !bytes.contains(&0) && opaque.lines().any(|line| header(line).is_some()),
                "invalid legacy INI"
            );
            return Ok(opaque);
        }
    };
    let (pairs, tail) = bytes[2..].as_chunks::<2>();
    ensure!(tail.is_empty(), "incomplete UTF-16 code unit");
    let units: Vec<_> = pairs.iter().copied().map(endian).collect();
    Ok(String::from_utf16(&units)?)
}

fn encode(original: &[u8], text: &str) -> Vec<u8> {
    let endian = match original {
        [0xff, 0xfe, ..] => u16::to_le_bytes,
        [0xfe, 0xff, ..] => u16::to_be_bytes,
        [0xef, 0xbb, 0xbf, ..] => return [&original[..3], text.as_bytes()].concat(),
        _ if std::str::from_utf8(original).is_err() => {
            // All replacement values are ASCII. Existing legacy bytes are
            // represented as the corresponding U+0000..U+00FF characters.
            return text.chars().map(|c| c as u8).collect();
        }
        _ => return text.as_bytes().to_owned(),
    };
    let mut bytes = original[..2].to_owned();
    bytes.extend(text.encode_utf16().flat_map(endian));
    bytes
}

#[cfg(test)]
mod tests {
    use std::{fs, net::Ipv4Addr};

    use tempfile::tempdir;

    use super::initialize;

    #[test]
    fn first_boot_persists_server_identity_and_credentials_for_offline_restart() {
        let temp = tempdir().unwrap();
        let dir = temp.path().join("Config/WindowsServer");
        let ip = Ipv4Addr::new(192, 0, 2, 55);
        let first = initialize(&dir, None, None, true, || Ok(ip)).unwrap();
        assert_eq!(first.ip, ip);
        assert_eq!(first.port, 8777);
        assert_eq!(first.console_port, 1234);
        assert_eq!(first.guid.len(), 32);
        assert!(first.guid.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(first.password.len(), 48);
        let settings = fs::read_to_string(dir.join("AstroServerSettings.ini")).unwrap();
        assert!(settings.contains(&format!("ServerGuid={}\n", first.guid)));
        assert!(settings.contains(&format!("ConsolePassword={}\n", first.password)));
        assert!(settings.contains("ActiveSaveFileDescriptiveName=SAVE_1\n"));
        assert!(settings.contains("VerbosePlayerProperties=True\n"));
        let engine = fs::read_to_string(dir.join("Engine.ini")).unwrap();
        assert!(engine.contains("[URL]\nPort=8777\n"));
        assert!(engine.contains("[SystemSettings]\nnet.AllowEncryption=False\n"));
        let next = initialize(&dir, None, None, true, || panic!("IP already set")).unwrap();
        assert_eq!(next.ip, ip);
        assert_eq!(next.guid, first.guid);
        assert!(next.password == first.password);
        assert!(fs::read_to_string(dir.join("AstroServerSettings.ini")).unwrap() == settings);
    }

    #[test]
    fn prepared_server_retains_custom_ports_players_and_quoted_credentials() {
        let temp = tempdir().unwrap();
        let dir = temp.path();
        let server = dir.join("AstroServerSettings.ini");
        let players = "PlayerProperties=(Name=Sam)\nPlayerProperties=(Name=Lee)\n";
        fs::write(
            &server,
            format!(
                "[/Script/Astro.AstroServerSettings]\nPublicIP=192.0.2.56\n\
                 ConsolePort=1235\nConsolePassword=\"a=b;!\"\nServerGuid=fixture\n\
                 ActiveSaveFileDescriptiveName=SAVE_3\nServerPassword=fixture\n{players}"
            ),
        )
        .unwrap();
        let engine = dir.join("Engine.ini");
        let paths = "[Core.System]\nPaths=first\nPaths=second\n";
        fs::write(&engine, format!("[URL]\nPort=7777\n{paths}")).unwrap();
        let game = initialize(dir, None, None, false, || panic!("IP already set")).unwrap();
        assert_eq!(game.ip, Ipv4Addr::new(192, 0, 2, 56));
        assert_eq!(game.port, 7777);
        assert_eq!(game.console_port, 1235);
        assert_eq!(game.guid, "fixture");
        assert_eq!(game.password, "a=b;!");
        let saved = fs::read_to_string(server).unwrap();
        assert!(saved.contains("ConsolePassword=\"a=b;!\"\n"));
        assert!(saved.contains("ServerPassword=fixture\n"));
        assert!(saved.contains("ActiveSaveFileDescriptiveName=SAVE_3\n"));
        assert!(saved.contains(players));
        let saved = fs::read_to_string(engine).unwrap();
        assert!(saved.contains(paths));
        assert!(saved.contains("net.AllowEncryption=True\n"));
    }

    #[test]
    fn invalid_console_port_does_not_write_either_file_or_expose_credentials() {
        let temp = tempdir().unwrap();
        let server = temp.path().join("AstroServerSettings.ini");
        let input = "[/Script/Astro.AstroServerSettings]\nConsolePassword=private\nConsolePort=0\n";
        fs::write(&server, input).unwrap();
        let result = initialize(temp.path(), Some(Ipv4Addr::LOCALHOST), None, true, || {
            panic!("explicit IP")
        });
        let error = result.err().expect("invalid console port");
        assert!(!format!("{error:#}").contains("private"));
        assert_eq!(fs::read_to_string(server).unwrap(), input);
        assert!(!temp.path().join("Engine.ini").exists());
    }
}
