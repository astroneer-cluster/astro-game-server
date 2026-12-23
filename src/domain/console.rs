use std::collections::BTreeMap;

use anyhow::{Context, Result, bail, ensure};

pub(crate) enum Command {
    Message(String),
    Info,
    List(Option<&'static str>),
    Player(String),
    SetCategory(String, &'static str),
    Kick(String),
    Whitelist(Option<bool>),
    Saves,
    Save(Option<String>),
    Load(String),
}

const USAGE: &str = "\
help [command [subcommand]]
shutdown
restart (unsupported)
info
list [all|unlisted|whitelisted|blacklisted|admin|owner]
player get <name or GUID>
player set <name or GUID> <unlisted|whitelisted|blacklisted|admin>
kick <name or GUID>
whitelist status
whitelist enable
whitelist disable
savegame list
savegame save [name]
savegame load <name>
savegame new [name] (disabled under Wine)";

fn help(topic: &[&str]) -> Result<String> {
    let usage = USAGE
        .lines()
        .filter(|line| {
            line.split_whitespace()
                .take(topic.len())
                .eq(topic.iter().copied())
        })
        .collect::<Vec<_>>()
        .join("\n");
    ensure!(!usage.is_empty(), "Unknown help topic. Try 'help'.");
    Ok(usage)
}

fn category(value: &str) -> Result<&'static str> {
    match value {
        "unlisted" => Ok("Unlisted"),
        "whitelisted" => Ok("Whitelisted"),
        "blacklisted" => Ok("Blacklisted"),
        "admin" => Ok("Admin"),
        _ => bail!("Invalid player category"),
    }
}

fn save_name(value: &str) -> Result<String> {
    ensure!(
        !value.is_empty()
            && value.len() <= 128
            && value.trim() == value
            && !value.ends_with('.')
            && value
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-' | '.')),
        "Invalid save name"
    );
    Ok(value.to_owned())
}

impl Command {
    pub(crate) fn parse(line: &str) -> Result<Self> {
        ensure!(!line.contains(['\r', '\n', '\0']), "Invalid console input");
        let words = shlex::split(line).context("Unclosed quote or escape")?;
        let args: Vec<_> = words.iter().map(String::as_str).collect();
        ensure!(!args.contains(&""), "Empty argument");
        Ok(match args.as_slice() {
            ["help", topic @ ..] if topic.len() <= 2 => Self::Message(help(topic)?),
            ["restart"] => Self::Message("The restart command is unavailable".into()),
            ["info"] => Self::Info,
            ["list"] | ["list", "all"] => Self::List(None),
            ["list", "owner"] => Self::List(Some("Owner")),
            ["list", filter] => Self::List(Some(category(filter)?)),
            ["player", "get", player] => Self::Player((*player).into()),
            ["player", "set", player, value] => {
                Self::SetCategory((*player).into(), category(value)?)
            }
            ["kick", player] => Self::Kick((*player).into()),
            ["whitelist", "status"] => Self::Whitelist(None),
            ["whitelist", "enable"] => Self::Whitelist(Some(true)),
            ["whitelist", "disable"] => Self::Whitelist(Some(false)),
            ["savegame", "list"] => Self::Saves,
            ["savegame", "save"] | ["save"] => Self::Save(None),
            ["savegame", "save", name] | ["save", name] => Self::Save(Some(save_name(name)?)),
            ["savegame", "load", name] | ["load", name] => Self::Load(save_name(name)?),
            ["savegame", "new", rest @ ..] | ["new", rest @ ..] if rest.len() <= 1 => {
                if let Some(name) = rest.first() {
                    save_name(name)?;
                }
                Self::Message("Creating a new world can crash the server under Wine. Create it in-game instead.".into())
            }
            _ => bail!("Invalid command or arguments. Try 'help'."),
        })
    }
}

pub(crate) struct Snapshot {
    pub online: BTreeMap<String, String>,
    pub active_save: Option<String>,
    pub saved_at: Option<String>,
}

impl Snapshot {
    pub(crate) fn changes_since(&self, previous: &Self) -> Vec<(&'static str, String)> {
        let mut events = Vec::new();
        for (id, name) in &self.online {
            if !previous.online.contains_key(id) {
                events.push((
                    "player_join",
                    format!("Player '{name}'({id}) joined the game"),
                ));
            }
        }
        for (id, name) in &previous.online {
            if !self.online.contains_key(id) {
                events.push((
                    "player_leave",
                    format!("Player '{name}'({id}) left the game"),
                ));
            }
        }
        if self.active_save != previous.active_save {
            if let Some(name) = &self.active_save {
                events.push(("savegame_change", format!("Savegame changed to '{name}'")));
            }
        } else if self.saved_at.is_some() && self.saved_at != previous.saved_at {
            events.push(("save", "Game saved!".into()));
        }
        events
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
