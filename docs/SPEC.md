# Game runtime image

The repository builds the game runtime for Linux amd64 and arm64 from the local launcher source and a pinned Wine 10.19 base. It publishes both verified platforms to one GHCR image for each release tag. The image contains the launcher, Wine and a pinned DepotDownloader. Operators download their dedicated server build from Steam and supply the world and settings at runtime.

The [Python launcher contract](python-launcher.md) covers the wheel, source entry points, and prepared build validation.

The [Rust migration SPEC](rust-migration.md) defines the replacement launcher, the standalone Docker profile, and the staged cluster cutover.

## Compose and K3s

- Retain the `/astrotux` working directory, `./venv`, `/opt/wine/bin/wine`, `/usr/local/bin/box64` on arm64, and the `python3 AstroTuxLauncher.py start` command. The launcher implementation lives under `src/astro_game_server/`.
- Compose mounts a prepared build at `/astrotux/AstroneerServer` and supplies a writable `Astro/Saved` within that mount. With auto updates disabled, validate the local build before contacting PlayFab or opening game configuration. Report a missing build as a startup failure. Explicit install and update remain available.
- The K3s entrypoint prepares a missing server build from Steam and launches the existing Python command as a direct child of Bash PID 1. Preserve supplied settings, supplying the container Wine path and arm64 wrapper. Use the existing game shutdown hook and 120-second grace period.
- Keep the launcher and repository changes under the existing GPL-3.0 license. Include the license and identify the corresponding source revision in the image.

## Release acceptance

Both architectures must build and run the launcher with the selected Wine and DepotDownloader present. Verify the prepared-build path with the update service unavailable. Before proposing a new deployment default, verify external Steam entry, checker readiness, graceful shutdown and saved progress after restart and Pod replacement. Approve a new template revision for dynamic K3s workloads.
