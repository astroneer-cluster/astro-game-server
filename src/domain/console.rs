use anyhow::Result;

pub(crate) struct Command;

impl Command {
    pub(crate) fn parse(_line: &str) -> Result<Self> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_categories_arguments_and_unsafe_names() {
        for line in [
            "player set pat owner",
            "player set pat pending",
            "list nonexistent",
            "whitelist",
            "kick",
            "kick 'broken",
            "savegame save '../escape'",
            "savegame load 'name\nDSServerShutdown'",
            "savegame load ''",
            "savegame new 'a:b'",
            "savegame save first second",
            "help player invalid",
            "DSServerShutdown",
        ] {
            assert!(Command::parse(line).is_err(), "{line}");
        }
    }

    #[test]
    fn accepts_original_commands_including_quoted_names_and_read_only_categories() {
        for line in [
            "help",
            "help savegame load",
            "info",
            "list owner",
            "list all",
            "whitelist disable",
            "player get 'Space Pilot'",
            "player set \"Space Pilot\" whitelisted",
            "savegame save",
            "savegame list",
            "savegame load 'World 1'",
            "savegame new",
            "restart",
        ] {
            assert!(Command::parse(line).is_ok(), "{line}");
        }
    }
}
