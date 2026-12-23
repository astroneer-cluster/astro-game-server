use std::{net::Ipv4Addr, path::Path};

use anyhow::Result;

pub struct GameSettings {
    pub ip: Ipv4Addr,
    pub port: u16,
    pub guid: String,
    pub console_port: u16,
    pub password: String,
}

pub fn configure(
    _directory: &Path,
    _ip: Ipv4Addr,
    _port: u16,
    _initialize_rcon: bool,
) -> Result<()> {
    todo!()
}

pub fn initialize(
    _directory: &Path,
    _ip: Option<Ipv4Addr>,
    _port: Option<u16>,
    _disable_encryption: bool,
    _lookup: impl FnOnce() -> Result<Ipv4Addr>,
) -> Result<GameSettings> {
    todo!()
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
