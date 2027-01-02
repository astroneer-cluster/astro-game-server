use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use super::notify::{Notifications, Status};

#[derive(Serialize, Deserialize)]
struct FileConfig {
    launcher: Config,
}

#[derive(Serialize, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Config {
    pub auto_update_server: bool,
    pub check_network: bool,
    #[serde(rename = "OverwritePublicIP")]
    pub overwrite_public_ip: bool,
    #[serde(rename = "notifications")]
    pub notifications: Notifications,
    #[serde(rename = "status")]
    pub status: Status,
    pub log_debug_messages: bool,
    pub astro_server_path: PathBuf,
    pub override_wine_path: PathBuf,
    pub wine_prefix_path: PathBuf,
    pub wine_boot_timeout: u64,
    pub log_path: PathBuf,
    #[serde(rename = "PlayfabAPIInterval")]
    pub playfab_api_interval: u64,
    pub server_status_interval: f64,
    pub disable_encryption: bool,
    pub wrapper_path: PathBuf,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            auto_update_server: true,
            check_network: true,
            overwrite_public_ip: false,
            notifications: Notifications::default(),
            status: Status::default(),
            log_debug_messages: false,
            astro_server_path: "AstroneerServer".into(),
            override_wine_path: PathBuf::new(),
            wine_prefix_path: "winepfx".into(),
            wine_boot_timeout: 300,
            log_path: "logs".into(),
            playfab_api_interval: 2,
            server_status_interval: 3.0,
            disable_encryption: false,
            wrapper_path: PathBuf::new(),
        }
    }
}

impl Config {
    pub fn load(path: &Path, managed: bool, generate: bool) -> Result<Self> {
        let mut original = None;
        let cfg = match fs::read_to_string(path) {
            Ok(text) => {
                // TOML diagnostics can include complete input lines (including secrets).
                let mut doc: toml::Table =
                    toml::from_str(&text).map_err(|_| anyhow::anyhow!("invalid TOML"))?;
                let launcher = doc
                    .entry("launcher")
                    .or_insert_with(|| toml::Value::Table(toml::Table::new()));
                if managed && let Some(table) = launcher.as_table_mut() {
                    table.entry("AutoUpdateServer").or_insert(false.into());
                }
                original = Some(text);
                doc.try_into::<FileConfig>()
                    .map_err(|_| anyhow::anyhow!("invalid launcher settings"))?
                    .launcher
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let doc = FileConfig {
                    launcher: Self {
                        auto_update_server: !managed,
                        check_network: !managed,
                        ..Default::default()
                    },
                };
                doc.launcher
            }
            Err(e) => return Err(e).context("read configuration"),
        };
        ensure!(
            (1..=3600).contains(&cfg.wine_boot_timeout),
            "invalid WineBootTimeout"
        );
        ensure!(
            (1..=3600).contains(&cfg.playfab_api_interval),
            "invalid PlayfabAPIInterval"
        );
        ensure!(
            (0.05..=3600.).contains(&cfg.server_status_interval),
            "invalid ServerStatusInterval"
        );
        ensure!(
            !cfg.astro_server_path.as_os_str().is_empty()
                && !cfg.wine_prefix_path.as_os_str().is_empty(),
            "empty game or Wine path"
        );
        if generate {
            write_config(path, original.as_deref(), &cfg)?;
        }
        Ok(cfg)
    }
}

fn write_config(path: &Path, original: Option<&str>, cfg: &Config) -> Result<()> {
    use toml_edit::DocumentMut;
    // Serialize the nested tables under [launcher], including notifications and status.
    #[derive(Serialize)]
    struct Document<'a> {
        launcher: &'a Config,
    }
    let defaults = toml::to_string_pretty(&Document { launcher: cfg })?;
    let output = if let Some(text) = original {
        let mut existing = text
            .parse::<DocumentMut>()
            .map_err(|_| anyhow::anyhow!("invalid TOML"))?;
        let generated = defaults
            .parse::<DocumentMut>()
            .map_err(|_| anyhow::anyhow!("invalid generated TOML"))?;
        fill_missing(existing.as_table_mut(), generated.as_table());
        let updated = existing.to_string();
        if updated == text {
            return Ok(());
        }
        updated
    } else {
        defaults
    };
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(output.as_bytes())?;
    if original.is_some() {
        ensure!(!path.is_symlink(), "cannot replace a configuration symlink");
        tmp.as_file()
            .set_permissions(fs::metadata(path)?.permissions())?;
        tmp.persist(path)?;
    } else {
        tmp.persist_noclobber(path)?;
    }
    Ok(())
}

fn fill_missing(target: &mut dyn toml_edit::TableLike, defaults: &dyn toml_edit::TableLike) {
    for (key, value) in defaults.iter() {
        if let Some(current) = target.get_mut(key) {
            if let (Some(child), Some(template)) =
                (current.as_table_like_mut(), value.as_table_like())
            {
                fill_missing(child, template);
            }
        } else {
            target.insert(key, value.clone());
        }
    }
}
