# Astro Game Server

The Astroneer Cluster game server image runs the ASTRONEER Windows dedicated server on Linux with Wine and AstroTuxLauncher. It supports `linux/amd64` and `linux/arm64`. The game image contains the launcher and runtime tools. Operators supply the Steam server build, settings, and world data.

## Run with Astroneer Cluster

Install Docker Engine, the Compose plugin, and Python 3. Use the [orchestrator checkout](https://github.com/astroneer-cluster/orchestrator) and follow the [dedicated server setup guide](https://github.com/astroneer-cluster/astroneeer-cluster/blob/main/docs/dedicated-server.md) to prepare Steam App `728470`. Choose a published version from the [container package](https://github.com/orgs/astroneer-cluster/packages/container/package/astro-game-server).

From the orchestrator checkout on the Linux host:

```bash
astro_home="$HOME/.astroneer"
game_image="ghcr.io/astroneer-cluster/astro-game-server:<published-version-tag>"
build_dir="$astro_home/installs/dedicated-server/<installed-game-version>"

docker pull "$game_image"
docker build -t astro-checker:local astro-checker
python3 servers/install.py factory --home "$astro_home" \
  --install-dir "$build_dir" --port 8777 --game-image "$game_image"

cd "$astro_home/servers/factory"
docker compose --project-name factory -f compose.yml -f compose.checker.yml up -d
```

Replace the placeholders with the image release tag and installed Steam build version. For an installed server use an image digest to select the exact image. The installer mounts the selected build read-only and writes settings and worlds to the server's private `saved/` directory. Compose starts the launcher with game updates disabled. The checker observes the UDP binding, RCON response, and loaded world. Confirm external entry using a Steam client. [Compose and world storage guide](https://github.com/astroneer-cluster/astroneeer-cluster/blob/main/docs/dedicated-server.md#create-and-start-a-project)

K3s image changes are reviewed with the cluster's game template, storage, and graceful shutdown configuration. Use an approved deployment profile and keep the world on its per-server PVC. [K3s deployment guide](https://github.com/astroneer-cluster/astroneeer-cluster/blob/main/deploy/k3s/README.md)

## Build and release

```bash
docker build --build-arg SOURCE_REVISION="$(git rev-parse HEAD)" -t astro-game-server:local .
bash docker/smoke-test.sh astro-game-server:local
```

The [image workflow](.github/workflows/image.yml) builds and checks each architecture on its native runner. A version tag such as `v0.1.0` on a commit in `main` publishes the checked builds under one GHCR tag. After the first release, set the package visibility to **Public** in GitHub and verify the version can be pulled without signing in. [GitHub Container Registry guide](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-container-registry#pushing-container-images)

The Dockerfile pins the Wine base and DepotDownloader archives. `requirements.lock` pins the Python dependencies and their hashes. The runtime contract and deployment acceptance checks are in the [SPEC](docs/SPEC.md).

## Launcher development

Project development and verification rules are in [AGENTS.md](AGENTS.md). Use the [runtime verification skill](.agents/skills/astro-game-server-runtime/SKILL.md) for launcher, image, and deployment changes.

Launcher source lives in `src/astro_game_server/`. The installed command is `astro-game-server`. The root `AstroTuxLauncher.py` script is the entry point used by the orchestrator and K3s. To check the launcher from a Linux checkout with Python 3.13:

```bash
python3 -m venv .venv
source .venv/bin/activate
python -m pip install --require-hashes -r requirements.lock
python -m pip install --no-deps -e .
python -m unittest discover -s tests -v
astro-game-server --help
python AstroTuxLauncher.py --help
```

The first Rust migration increment checks a prepared Steam build locally. Run it from the repository with Rust 1.96:

```bash
cargo run --locked --bin astro-game-launcher -- preflight /path/to/dedicated-server
```

The command prints the version from a valid build. See the [Rust migration SPEC](docs/rust-migration.md) for standalone Docker and cluster cutover requirements.

## License

This repository retains the upstream launcher's [GNU GPL version 3](LICENSE). The image carries the license and points to the source revision used for the build.

The launcher builds on [ricky-davis/AstroLauncher](https://github.com/ricky-davis/AstroLauncher). Thanks to Spyci and Konsti for helping clarify dedicated server behavior.

## Upstream

- [birdhimself/AstroTuxLauncher](https://github.com/birdhimself/AstroTuxLauncher), the parent fork.
- [JoeJoeTV/AstroTuxLauncher](https://github.com/JoeJoeTV/AstroTuxLauncher), the original launcher.
