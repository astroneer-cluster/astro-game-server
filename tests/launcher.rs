#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn cli(root: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_astro-game-launcher"));
    cmd.current_dir(root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin");
    cmd
}

fn executable(file: &Path, shell: &str) {
    fs::write(file, format!("#!/bin/sh\nset -eu\n{shell}\n")).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn generates_a_nested_config_and_preserves_existing_operator_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("home/launcher.toml");
    let out = cli(tmp.path())
        .args(["genconfig", "--config_path"])
        .arg(&config)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let table: toml::Table = toml::from_str(&fs::read_to_string(&config).unwrap()).unwrap();
    assert_eq!(
        table["launcher"]["AstroServerPath"].as_str(),
        Some("AstroneerServer")
    );
    assert_eq!(table["launcher"]["WineBootTimeout"].as_integer(), Some(300));
    let original = "[launcher]\nAutoUpdateServer = false\n# preserve comment\nCustom = 42\n";
    fs::write(&config, original).unwrap();
    assert!(
        cli(tmp.path())
            .args(["genconfig", "-c"])
            .arg(&config)
            .status()
            .unwrap()
            .success()
    );
    let generated = fs::read_to_string(&config).unwrap();
    assert!(generated.contains("# preserve comment"));
    let doc: toml::Table = toml::from_str(&generated).unwrap();
    assert_eq!(doc["launcher"]["AutoUpdateServer"].as_bool(), Some(false));
    assert_eq!(doc["launcher"]["Custom"].as_integer(), Some(42));
    assert_eq!(
        doc["launcher"]["AstroServerPath"].as_str(),
        Some("AstroneerServer")
    );
    assert_eq!(
        doc["launcher"]["status"]["Interval"].as_integer(),
        Some(120)
    );
    assert!(
        cli(tmp.path())
            .args(["genconfig", "-c"])
            .arg(&config)
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(fs::read_to_string(config).unwrap(), generated);
}

#[test]
fn rejects_bad_config_without_printing_the_secret_or_starting_download() {
    let tmp = tempfile::tempdir().unwrap();
    for bad in [
        "WineBootTimeout = 0",
        "ServerStatusInterval = nan",
        "PlayfabAPIInterval = 0",
        "AutoUpdateServer = 'private-token'",
    ] {
        fs::write(
            tmp.path().join("launcher.toml"),
            format!("[launcher]\n{bad}\n"),
        )
        .unwrap();
        let out = cli(tmp.path()).arg("start").output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            error.contains("launcher.toml") && !error.contains("private-token"),
            "{error}"
        );
    }
}

#[test]
fn explicit_install_and_update_prepare_missing_build_and_respect_cli_paths() {
    for operation in ["install", "update"] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let tool = root.join("depot tool");
        executable(
            &tool,
            r#"
test "$#" = 7 && test "$1 $2 $3 $4 $5 $7" = '-app 728470 -os windows -dir -validate' || exit 9
test "$6" = "$PWD/new build"
mkdir -p "$6"
echo fixture > "$6/AstroServer.exe"
echo '1.47.12.0-DS-SHP' > "$6/build.version""#,
        );
        fs::write(
            root.join("custom.toml"),
            "[launcher]\nAutoUpdateServer=false\n",
        )
        .unwrap();
        let out = cli(root)
            .args([operation, "-c", "custom.toml", "-p", "new build", "-d"])
            .arg(tool)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        assert!(root.join("new build/AstroServer.exe").exists());
        assert!(!root.join("AstroneerServer").exists());
    }
}

#[test]
fn rejects_failed_and_partial_downloads_including_managed_first_boot() {
    for operation in ["install", "update", "serve"] {
        for script in ["exit 5", "exit 0"] {
            let tmp = tempfile::tempdir().unwrap();
            let tool = tmp.path().join("depot");
            executable(&tool, &format!("touch attempted\n{script}"));
            let out = cli(tmp.path())
                .args([operation, "--depotdl_exec"])
                .arg(tool)
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(1), "{out:?}");
            assert!(tmp.path().join("attempted").exists());
            assert!(!tmp.path().join("AstroneerServer/Astro").exists());
        }
    }
}

#[test]
fn failed_install_cannot_be_mistaken_for_a_valid_build_on_the_next_launch() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let build = root.join("AstroneerServer");
    let tool = root.join("depot");
    fs::write(
        root.join("launcher.toml"),
        "[launcher]\nAutoUpdateServer=false\n",
    )
    .unwrap();
    fs::create_dir_all(build.join("Astro/Saved/Config")).unwrap();
    fs::write(build.join("Astro/Saved/Config/settings"), "preserve").unwrap();
    fs::write(build.join("AstroServer.exe"), "original").unwrap();
    fs::write(build.join("build.version"), "1.10.0").unwrap();
    executable(&tool, "echo partial > \"$6/AstroServer.exe\"; exit 1");
    let install = || {
        cli(root)
            .args(["install", "-d"])
            .arg(&tool)
            .output()
            .unwrap()
    };
    assert!(!install().status.success());
    let check = || cli(root).arg("preflight").arg(&build).output().unwrap();
    assert!(!check().status.success());
    assert!(!cli(root).arg("start").output().unwrap().status.success());
    assert!(!root.join("winepfx").exists());
    executable(
        &tool,
        "echo complete > \"$6/AstroServer.exe\"; echo 1.11.0 > \"$6/build.version\"",
    );
    assert!(install().status.success());
    assert_eq!(String::from_utf8(check().stdout).unwrap().trim(), "1.11.0");
    assert_eq!(
        fs::read_to_string(build.join("Astro/Saved/Config/settings")).unwrap(),
        "preserve"
    );
}

#[test]
fn prepared_mode_rejects_missing_artifacts_before_any_other_side_effect() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(
        root.join("launcher.toml"),
        "[launcher]\nAutoUpdateServer=false\nAstroServerPath='shared'\n",
    )
    .unwrap();
    fs::create_dir(root.join("shared")).unwrap();
    let tool = root.join("depot");
    executable(&tool, "touch should-not-install");
    for missing in ["AstroServer.exe", "build.version"] {
        let out = cli(root).args(["start", "-d"]).arg(&tool).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{out:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains(missing));
        assert!(!root.join("should-not-install").exists());
        assert!(!root.join("shared/Astro").exists());
        fs::write(root.join("shared/AstroServer.exe"), "fixture").unwrap();
    }
}

#[test]
fn prepared_mode_invokes_wineboot_via_wrapper_and_propagates_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("launcher.toml"),"[launcher]\nAutoUpdateServer=false\nOverrideWinePath='./wine'\nWrapperPath='./wrapper'\nCheckNetwork=false\nWinePrefixPath='test prefix'\n").unwrap();
    let build = root.join("AstroneerServer");
    fs::create_dir(&build).unwrap();
    fs::write(build.join("AstroServer.exe"), "fixture").unwrap();
    fs::write(build.join("build.version"), "1.47.12.0\n").unwrap();
    executable(&root.join("wrapper"), "echo wrapped > wrapped\nexec \"$@\"");
    executable(
        &root.join("wine"),
        r#"test "$1" = wineboot
test -z "$(printenv DISPLAY || true)"
test "$WINEDEBUG" = -all
echo "$WINEPREFIX" > booted
exit 5"#,
    );
    let out = cli(root)
        .env("ASTRO_PUBLIC_IP", "192.0.2.14")
        .env("ASTRO_PORT", "27001")
        .env("DISPLAY", ":0")
        .arg("start")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("wineboot"),
        "{out:?}"
    );
    assert!(build.join("wrapped").exists());
    assert_eq!(
        fs::read_to_string(build.join("booted")).unwrap().trim(),
        root.join("test prefix").to_str().unwrap()
    );
    let dir = build.join("Astro/Saved/Config/WindowsServer");
    assert!(
        fs::read_to_string(dir.join("Engine.ini"))
            .unwrap()
            .contains("Port=27001")
    );
    assert!(
        fs::read_to_string(dir.join("AstroServerSettings.ini"))
            .unwrap()
            .contains("PublicIP=192.0.2.14")
    );
}

#[test]
fn termination_cancels_a_running_download_and_reaps_the_child() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let tool = root.join("installer");
    executable(&tool, "echo $$ > child.pid\nexec sleep 30");
    let mut child = cli(root)
        .args(["install", "-d"])
        .arg(&tool)
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !root.join("child.pid").exists() {
        assert!(
            child.try_wait().unwrap().is_none(),
            "installer never started"
        );
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(20));
    }
    assert!(
        Command::new("kill")
            .arg("-TERM")
            .arg(child.id().to_string())
            .status()
            .unwrap()
            .success()
    );
    while child.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "shutdown timeout");
        thread::sleep(Duration::from_millis(20));
    }
    let pid = fs::read_to_string(root.join("child.pid")).unwrap();
    assert!(!Path::new("/proc").join(pid.trim()).exists());
}

#[test]
fn stops_wineboot_at_the_configured_deadline() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(
        root.join("launcher.toml"),
        "[launcher]\nAutoUpdateServer=false\nOverrideWinePath='./wine'\nWineBootTimeout=1\n",
    )
    .unwrap();
    let build = root.join("AstroneerServer");
    fs::create_dir(&build).unwrap();
    fs::write(build.join("AstroServer.exe"), "fixture").unwrap();
    fs::write(build.join("build.version"), "1.47.12.0\n").unwrap();
    executable(&root.join("wine"), "exec sleep 20");
    executable(
        &root.join("wineserver"),
        r#"test "$*" = '-k -w'
echo "$WINEPREFIX" > cleanup"#,
    );
    let start = std::time::Instant::now();
    let out = cli(root)
        .env("ASTRO_PUBLIC_IP", "192.0.2.14")
        .arg("start")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("timeout"),
        "{out:?}"
    );
    assert!(start.elapsed().as_secs() < 5);
    assert_eq!(
        fs::read_to_string(build.join("cleanup")).unwrap().trim(),
        root.join("winepfx").to_str().unwrap()
    );

    // A second start must be able to acquire the same prefix after timeout.
    executable(
        &root.join("wine"),
        "test \"$1\" = wineboot; echo restarted > retried; exit 1",
    );
    let retry = cli(root)
        .env("ASTRO_PUBLIC_IP", "192.0.2.14")
        .arg("start")
        .output()
        .unwrap();
    assert_eq!(retry.status.code(), Some(1), "{retry:?}");
    assert!(build.join("retried").is_file(), "{retry:?}");
}

#[test]
fn default_launcher_keeps_steam_encryption_enabled() {
    let tmp = tempfile::tempdir().unwrap();
    let out = cli(tmp.path()).arg("genconfig").output().unwrap();
    assert!(out.status.success());
    let doc = fs::read_to_string(tmp.path().join("launcher.toml")).unwrap();
    let table: toml::Table = toml::from_str(&doc).unwrap();
    assert_eq!(
        table["launcher"]["DisableEncryption"].as_bool(),
        Some(false)
    );
}

#[test]
fn busy_prefix_is_not_booted_or_killed() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::write(
        root.join("launcher.toml"),
        "[launcher]\nAutoUpdateServer=false\nOverrideWinePath='./wine'\n",
    )
    .unwrap();
    let build = root.join("AstroneerServer");
    fs::create_dir(&build).unwrap();
    fs::write(build.join("AstroServer.exe"), "fixture").unwrap();
    fs::write(build.join("build.version"), "1.47.12.0\n").unwrap();
    fs::create_dir(root.join("winepfx")).unwrap();
    let lock = fs::File::create(root.join("winepfx/.astro-game-launcher.lock")).unwrap();
    lock.lock().unwrap();
    executable(&root.join("wine"), "touch booted; exit 1");
    executable(&root.join("wineserver"), "touch killed");
    let output = cli(root)
        .env("ASTRO_PUBLIC_IP", "192.0.2.14")
        .arg("start")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!build.join("booted").exists());
    assert!(!build.join("killed").exists());
    assert!(
        !build.join("Astro").exists(),
        "busy start changed the game settings"
    );
}

#[test]
fn busy_managed_start_cannot_download_over_a_live_build() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir(root.join("winepfx")).unwrap();
    let lock = fs::File::create(root.join("winepfx/.astro-game-launcher.lock")).unwrap();
    lock.lock().unwrap();
    let tool = root.join("installer");
    executable(&tool, "touch attempted; exit 1");
    let output = cli(root).args(["serve", "-d"]).arg(tool).output().unwrap();
    assert!(!output.status.success());
    assert!(!root.join("attempted").exists());
}
