# Astro Game Server

[![Rust launcher](https://github.com/astroneer-cluster/astro-game-server/actions/workflows/rust.yml/badge.svg?branch=main)](https://github.com/astroneer-cluster/astro-game-server/actions/workflows/rust.yml)
[![Image build](https://github.com/astroneer-cluster/astro-game-server/actions/workflows/image.yml/badge.svg?branch=main)](https://github.com/astroneer-cluster/astro-game-server/actions/workflows/image.yml)
[![Release](https://img.shields.io/github/v/release/astroneer-cluster/astro-game-server)](https://github.com/astroneer-cluster/astro-game-server/releases)
[![Docker image](https://img.shields.io/badge/GHCR-astroneer--game--server-2496ED?logo=docker&logoColor=white)](https://github.com/astroneer-cluster/astro-game-server/pkgs/container/astroneer-game-server)
[![Platforms](https://img.shields.io/badge/platforms-linux%2Famd64%20%7C%20linux%2Farm64-555)](https://github.com/astroneer-cluster/astro-game-server/pkgs/container/astroneer-game-server)
[![GitHub issues](https://img.shields.io/github/issues/astroneer-cluster/astro-game-server)](https://github.com/astroneer-cluster/astro-game-server/issues)
[![License](https://img.shields.io/github/license/astroneer-cluster/astro-game-server)](https://github.com/astroneer-cluster/astro-game-server/blob/main/LICENSE)
[![Sponsor](https://img.shields.io/badge/Sponsor-%E2%9D%A4-ea4aaa?logo=githubsponsors)](https://github.com/sponsors/smallmiro)

Run a Windows ASTRONEER dedicated server under Wine on Linux amd64 or arm64. The Rust launcher installs Steam app `728470` with DepotDownloader, prepares the game settings and waits for PlayFab registration. Standalone Docker and Astroneer Cluster use the same image.

## Standalone Docker

Install Docker Engine and the Compose plugin on a Linux host. From this checkout, select a published tag or digest from [image builds](https://github.com/astroneer-cluster/astro-game-server/actions/workflows/image.yml) or [releases](https://github.com/astroneer-cluster/astro-game-server/releases). Set `ASTRO_IMAGE` to the complete image reference in your private `.env`. Keep that setting for later Compose commands.

```sh
# Example .env entry, replacing TAG with a published tag
# ASTRO_IMAGE=ghcr.io/astroneer-cluster/astroneer-game-server:TAG
docker compose pull game
docker compose up -d --no-build game
```

For a local build, leave `ASTRO_IMAGE` unset so the local tag is `astroneer-game-server:local`.

```sh
export ASTRO_PORT=8777
# Optional. Replace with your advertised IPv4 to skip automatic discovery.
# export ASTRO_PUBLIC_IP=203.0.113.10
docker compose up -d --build
docker compose logs -f game
```

Allow the first boot time to download the game and initialize Wine. Forward the selected UDP port to this host and use the same address and port in the Steam client's dedicated server list. Compose publishes only game UDP. Keep the RCON port private. No checker, router or management API is required.

Docker stores the build and `Astro/Saved` tree in the project's named `server` volume. Keep the same Compose project name and port settings across restarts. Put persistent environment choices in a private `.env` file. To update or recreate the server, stop it first and back up the volume.

If an update fails or is interrupted, retry the update before starting the game. The launcher keeps `.astro-download-in-progress` in the build directory until Steam completes validation. An interrupted download can leave files from different versions even when the executable and version file are present.

```sh
docker compose stop game
# Optional explicit update while the game is stopped
docker compose run --rm game update
docker compose up -d --force-recreate game
```

The launcher handles SIGTERM and SIGINT with a private RCON shutdown request. Allow 120 seconds. Avoid `docker compose down -v` on a world you want to keep. Verify progress by joining the same world again.

## Configuration

The image defaults to `serve`. It prepares a missing installation and reuses an existing valid build. Use `docker compose attach game` to access the console. Enter `help` for player, whitelist and save commands. Detach with Ctrl-P followed by Ctrl-Q.

To customize Wine, automatic updates, Discord, ntfy or status reporting, generate a file locally and mount it read-only at `/astrotux/launcher.toml`. Keep it private. Review `AutoUpdateServer` and `CheckNetwork` before mounting the generated file. Both are enabled by the general-purpose configuration generator.

```sh
docker compose run --rm --user "$(id -u):$(id -g)" -v "$PWD:/config" \
  game genconfig -c /config/launcher.toml
```

## Astroneer Cluster

For a prepared Steam build use `astro-game-launcher start -c /config/launcher.toml` with `AutoUpdateServer = false`. Bind the build read-only at `/astrotux/AstroneerServer` and bind a separate writable world at `/astrotux/AstroneerServer/Astro/Saved`. Keep the checker's UID and GID aligned with the game.

On K3s, new servers use this image since astroctl 0.10.0. For a server with the earlier image, stop it and use `astroctl cluster upgrade`. It changes the image and the start command together and can go back. A change of the image alone does not start the game. Servers created through the management API keep the earlier image until [cluster #49](https://github.com/astroneer-cluster/astroneeer-cluster/issues/49) is done.

## Build and verify

Use Rust 1.96 on Linux. The [development guidelines](AGENTS.md), [runtime skill](.agents/skills/astro-game-server-runtime/SKILL.md) and [SPEC](docs/SPEC.md) describe the tests and release criteria.

```sh
cargo fmt --check
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo run --locked -- preflight /path/to/dedicated-server
docker build --build-arg SOURCE_REVISION="$(git rev-parse HEAD)" -t astroneer-game-server:local .
cargo build --locked --example fixture
bash docker/check-image.sh astroneer-game-server:local
bash docker/smoke-test.sh astroneer-game-server:local
```

On x86_64 Linux, the Nix flake builds the Rust executable and retains the `AstroTuxLauncher` command. Its wrapper starts the game under `$XDG_DATA_HOME/AstroTuxLauncher` or `~/.local/share/AstroTuxLauncher` by default.

The [image workflow](.github/workflows/image.yml) verifies both platforms natively. The smoke test uses isolated game and PlayFab peers. Actual Steam gameplay and save recovery require a separate trial. Check [release status](https://github.com/astroneer-cluster/astro-game-server/issues/1) for live validation.

## Publish an image

In **Actions → Game runtime image → Run workflow**, select `main`. The workflow publishes `ghcr.io/astroneer-cluster/astroneer-game-server:sha-<full commit>` after both platforms pass. The run summary includes the immutable pull command. Pull requests and ordinary pushes to `main` run checks only.

For a versioned release, use the [release skill](.agents/skills/astro-game-server-release/SKILL.md). A version tag on a commit from `main` triggers the same checks and publishes the matching Docker tag. The skill writes the GitHub Release notes after verifying the image.

## License and upstream

This repository retains the upstream [GNU GPL version 3](LICENSE). The image includes the license and corresponding source revision. The launcher builds on [ricky-davis/AstroLauncher](https://github.com/ricky-davis/AstroLauncher). Thanks to Spyci and Konsti for helping clarify dedicated server behavior.

- Parent fork [birdhimself/AstroTuxLauncher](https://github.com/birdhimself/AstroTuxLauncher)
- Original launcher [JoeJoeTV/AstroTuxLauncher](https://github.com/JoeJoeTV/AstroTuxLauncher)
