# Python launcher contract

The Python package lives under `src/astro_game_server/`. The CLI parses commands and dispatches them, configuration owns the TOML schema, and the launcher owns the Wine and dedicated server lifecycle. The runtime modules share the package's relative imports.

- A built wheel installs `astro-game-server` and supports `python -m astro_game_server`. Both accept the same commands and options as `python3 AstroTuxLauncher.py`.
- Keep the legacy script entry point and process arguments for the existing Compose and K3s consumers. It can run from the source directory with the runtime requirements installed.
- Prepared builds with automatic updates disabled are validated locally before PlayFab and game startup. Explicit install and update keep using DepotDownloader.
- Configuration generation works without a game build or Wine. It retains explicit launcher settings and fills in defaults.

CI builds and installs the wheel, runs the regression suite, and checks the package and legacy CLI entry points. Live Steam, Wine, and K3s validation belongs to the runtime image rollout.
