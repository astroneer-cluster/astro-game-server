# Astro Game Server

Astro Game Server runs the Windows ASTRONEER dedicated server on Linux through Wine. It is the game runtime launcher for [Astroneer Cluster](https://github.com/astroneer-cluster/orchestrator).

For a managed Compose or K3s server, use the [cluster setup guide](https://github.com/astroneer-cluster/astroneeer-cluster/blob/main/docs/dedicated-server.md). Compose can reuse a prepared Steam build with a separate writable world directory per server. The checker reports readiness and the router controls lifecycle in K3s.

## Install the Python launcher

On a Linux host with Python 3.9 or later and Wine, install the launcher from this checkout:

```bash
python3 -m venv .venv
source .venv/bin/activate
python -m pip install .
astro-game-server --help
```

Run the launcher from a writable directory that will contain `launcher.toml`, the Wine prefix, and other runtime files. The `genconfig` command fills in launcher defaults. The `install` command explicitly downloads the dedicated server from Steam. Set `AutoUpdateServer = false` in the `[launcher]` section to start a prepared server build without checking for updates. Setup and backups are described in the [dedicated server guide](https://github.com/astroneer-cluster/astroneeer-cluster/blob/main/docs/dedicated-server.md).

The installed CLI also supports `python -m astro_game_server`. Existing Compose and K3s setups can use the legacy entry point `python3 AstroTuxLauncher.py start` from the checkout after installing `requirements.txt`.

## Develop the launcher

```bash
python -m pip install -e .
python -m unittest discover -s tests -v
```

CLI dispatch, TOML configuration, and Wine lifecycle code live in `src/astro_game_server/`. The [Python launcher contract](docs/python-launcher.md) describes the entry points and verification.

## License

The launcher retains the upstream [GNU General Public License version 3](LICENSE).

The launcher builds on [ricky-davis/AstroLauncher](https://github.com/ricky-davis/AstroLauncher). Thanks to Spyci and Konsti for helping clarify dedicated server behavior.

## Upstream

- [birdhimself/AstroTuxLauncher](https://github.com/birdhimself/AstroTuxLauncher), the parent fork.
- [JoeJoeTV/AstroTuxLauncher](https://github.com/JoeJoeTV/AstroTuxLauncher), the original launcher.
