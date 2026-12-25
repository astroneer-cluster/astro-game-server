# Game runtime image

The launcher runs an Astroneer Windows dedicated server under Wine on Linux. A single OCI image supports standalone Docker, prepared builds under Compose and isolated K3s trials. The image contains the Rust binary, the GPL-3.0 license, the pinned Wine 10.19 base, Box64 on arm64 and a checksum-verified DepotDownloader 3.4.0. The build and world come from runtime storage. The [migration contract](rust-migration.md) tracks rollout gates.

## Launch modes

| Command | Behavior |
| --- | --- |
| `serve` | Image default. Install a missing or invalid build using Steam app 728470 for Windows, then start. Keep a valid build unless automatic updates are enabled explicitly. |
| `start` | Use the supplied launcher configuration. Set `AutoUpdateServer = false` for a shared build. Reject incomplete files before invoking Wine, Steam, PlayFab or changing game settings. |
| `preflight DIR` | Validate the executable and version offline and print the numeric version. |
| `install` | Run DepotDownloader with validation. Require a complete build after exit zero. |
| `update` | Install a missing build or check for a newer Steam build. Attempt an update when the version service fails. Explicit failures return nonzero. Only automatic startup refresh may fall back to a still valid build. |
| `genconfig` | Create the TOML file or add missing defaults, keeping operator settings. Ordinary startup reads the file without rewriting it. |
| `configure` | Set an approved advertised IPv4 and UDP port in the specified WindowsServer INI directory. With `--initialize-rcon`, set TCP 1234 and create a password only when empty. |

Run `astro-game-launcher --help` for options. The working directory is `/astrotux`. Keep path arguments relative to that directory or use absolute paths. The default build directory is `AstroneerServer`. The game saves to `Astro/Saved` beneath it.

## Initialization and supervision

- Standalone Compose sets `ASTRO_PORT` to the same value as both sides of the UDP mapping, default 8777. Other callers can omit it to preserve the INI port. Supply `ASTRO_PUBLIC_IP` to override discovery. Without an override, preserve the saved IPv4 unless `OverwritePublicIP` is enabled. An empty address requires public IPv4 discovery.
- Preserve unrelated settings and repeated player records. Support UTF-8 and BOM-marked UTF-16. Preserve bytes in unmarked Windows code page names and player records when patching ASCII keys. Convert a legacy INI containing a non-ASCII RCON password to UTF-8 before migration. Validate both INIs before replacing individual files. Never print passwords, webhook URLs or PlayFab session tickets.
- Initialize the Wine prefix within `WineBootTimeout`. Check the UDP and local RCON ports, perform any requested diagnostics, authenticate with PlayFab and identify stale lobbies. Announce startup after a fresh matching lobby appears. The separate checker confirms actual world readiness.
- The Rust launcher is PID 1. SIGINT, SIGTERM and the console command `shutdown` request a loopback `DSServerShutdown`. Allow up to 100 seconds for game exit, reserving time for cleanup within the 120-second grace period. Surface unexpected exits and timeouts as errors. Keep RCON private.
- Operators may enable Discord or ntfy events and periodic HTTP status reports under `[launcher.notifications]` and `[launcher.status]`. Network delivery runs outside the supervision loop.

## Consumers and release gates

Use a read-only build at `/astrotux/AstroneerServer` with a separate writable `Astro/Saved` mount for cluster Compose. The checker reads the selected configuration through a private mount. K3s must supply the correct endpoint and use direct termination of PID 1. The old image's Python preStop hook cannot target this binary. Keep approved templates pinned during migration.

Verify Linux amd64 and arm64 natively. The offline TLS and RCON fixtures exercise process behavior and storage. Before rollout, verify external Steam entry, checker readiness, graceful shutdown and saved progress after restart and Pod replacement. Approve new revisions for dynamic workloads and retain rollback images.

## Image publication

Publish `ghcr.io/astroneer-cluster/astroneer-game-server` from the `astroneer-cluster/astro-game-server` source repository. Standalone Compose defaults to `astroneer-game-server:local` for local builds and accepts an explicit `ASTRO_IMAGE` for pull-only runs.

- Pull requests and pushes to main build and test both architectures without publishing.
- A manual GitHub Actions run on main publishes `sha-<full commit>`. A pushed version tag such as `v0.1.0` must point to a commit on main. Reject publication from other repositories and manual runs on other branches.
- Run the image and storage smoke checks before uploading each native build. Inspect the published manifest for exactly Linux amd64 and arm64 and report the digest. Confirm anonymous access separately when the package is public. Publishing an image does not update any running workload.

A request to release this repository includes the versioned image and GitHub Release notes in English. Verify the tag, source commit, published digest and platforms before creating the release. Include operator changes, pull instructions, verification evidence and remaining limitations. Resume an incomplete release without replacing an existing image. A manual image build alone creates no GitHub Release.

## Wine candidates

Verify the two pinned astro-wine versions on native amd64 and arm64 using the existing image and lifecycle checks. Follow the [performance trial](wine-benchmark.md) for live acceptance before changing the default base.
