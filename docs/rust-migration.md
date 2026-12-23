# Rust migration for Astro Game Server

The game server repository supplies a Rust launcher and a Linux Docker image for both standalone servers and Astroneer Cluster. The maintained launcher, game image, launcher tests, and game container startup and shutdown paths use Rust and the existing Wine and DepotDownloader runtime tools. The cutover removes Python sources, packaging, and interpreter dependencies from the game server repository and its shipped image. Historical releases and unrelated host administration tools in other repositories are outside this migration.

## Runtime contract

| Mode | Required behavior |
| --- | --- |
| Standalone Docker | The game repository can build and start the server with Docker Compose. It prepares a missing game build from Steam, uses persistent storage for the server installation and world settings, and publishes only the configured game UDP port. The default standalone port is `8777/UDP` in the game, Compose mapping, and advertised endpoint. Docker stop gives the launcher up to 120 seconds to shut down the game gracefully. |
| Cluster Compose | The operator supplies a shared read-only Steam build at `/astrotux/AstroneerServer` and a separate writable mount at `/astrotux/AstroneerServer/Astro/Saved`. Prepared mode skips Steam updates and the external latest-version lookup. Existing `launcher.toml` and INI settings continue to work. The checker shares the game network namespace and reads the selected instance's private configuration. |
| K3s | Game initialization sets the approved advertised IPv4 and UDP port for static, Direct and Playit profiles. The game launcher uses its per-server PVC for settings and worlds. The container's shutdown command requests a graceful stop within 120 seconds. Template and admission revisions for existing registrations stay valid through the rollout. |

Both modes use the same game image. Build and smoke test it on native Linux `amd64` and `arm64`. Use Wine on both architectures and Box64 on arm64. Preserve the behavior of explicit game installation, updating, configuration generation, optional launcher console and notifications, startup through PlayFab, and graceful server shutdown. Keep gameplay RCON reachable only over the existing private path. Preserve GPL-3.0 and the upstream attribution.

## Delivery order

1. Add a native Rust command for validating a prepared build. Run independent Linux CI and compare the results with the current launcher on prepared fixtures.
2. Port launcher configuration, Steam preparation, Wine supervision, server registration, and graceful shutdown. Port the remaining operator console and notification behavior. Exercise failure cases with mocked dependencies before testing real Steam and PlayFab.
3. Ship the Rust Docker candidate and a standalone Compose project with named storage and matched game port settings. Verify public Steam entry, save, stop, and container recreation using a disposable world.
4. Integrate the candidate into cluster Compose and K3s. Replace the Python commands inside the game and game-init containers with Rust entry points. Use the existing checker for UDP, RCON, and world readiness. Verify Direct and Playit endpoints, shutdown, PVC retention, Pod replacement, and rollback on an isolated instance for each profile.
5. Remove the Python launcher and wheel pipeline, interpreter installation, and compatibility entry point from the game server repository after consumers have migrated. Verify that the Linux game images have no Python runtime, both modes still start and stop, and the public release can be pulled by digest.

## First increment: prepared build preflight

`astro-game-launcher preflight INSTALL_DIR` runs without a game process, internet access, or third-party Rust crates. Rust 1.96 and edition 2024 match the other workspace builds. The command accepts a relative or absolute directory path as one OS-native argument, including paths with spaces.

- Require a nonempty regular file at `AstroServer.exe` and a regular `build.version` file. The first line of `build.version` is UTF-8 and contains at most 4096 bytes before the line ending. Accept a UTF-8 BOM, LF or CRLF, and a dotted ASCII numeric version followed by end of line, whitespace, or a hyphen suffix. Require at least two numeric components. For example, `1.47.12.0-DS-SHP` produces `1.47.12.0`.
- Print only the version followed by a newline on success. On a build failure, print a diagnostic naming the affected path to stderr and exit 1. On command usage errors, print usage to stderr and exit 2. Help prints usage and exits 0.
- Read the supplied files without creating or modifying files, launching Wine, invoking Steam, or contacting PlayFab. The Python launcher and current deployment image continue to serve production during this increment.
- CI runs `cargo fmt --check`, `cargo test --locked`, and `cargo clippy --all-targets --locked -- -D warnings` on native Linux `amd64` and `arm64`. A passing preflight validates metadata and executable presence. Game startup and persistence are verified in later increments.

## Rust candidate for issue #5

The new source and Docker candidate can replace the in-tree Python implementation independently of production rollout. Existing Compose and Kubernetes consumers use the previous immutable upstream image. Keep that fallback available until a new revision passes acceptance under cluster issue #49. No existing registration or live data is modified by building the candidate.

- Keep `preflight`, `genconfig`, `install`, `update`, `start` and the short and long path options. Explicit `start` with automatic updates disabled must reject an incomplete preparation before writing game configuration. Default Docker `serve` installs a missing build. Validate every download before launching.
- Accept cluster initialization through `configure --config-dir DIR --public-ip IPv4 --public-port PORT [--initialize-rcon]`. Preserve repeated player records, secrets, unknown INI settings, encoding and file permissions. Standalone uses `ASTRO_PUBLIC_IP` and `ASTRO_PORT` with a default of 8777. Generate persistent server identity and private RCON credentials on first use.
- Run the launcher directly as PID 1. Handle SIGINT and SIGTERM with a bounded RCON shutdown and Wine cleanup. Test readiness against new PlayFab lobby IDs, test local RCON commands, configuration and opt-in notifications against disposable doubles. Never print passwords, tokens or webhook URLs.
- Verify the Rust binary with both native Linux workflows, Docker Compose rendering, isolated volume recreation and a read-only build with writable Saved. Keep live Steam entry, gameplay recovery, checker integration and digest publication as separate release gates under #5, #1 and the orchestrator's #14.
