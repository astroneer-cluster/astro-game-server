# Astro Game Server Product Requirements

## Goal

Run an Astroneer dedicated server from one Linux Docker image for independent operators and for Astroneer Cluster. Keep the server build, world data, and launcher releases independently manageable.

| ID | Requirement | Acceptance criteria |
| --- | --- | --- |
| G-1 | Standalone Docker | From this repository, Compose can prepare and launch a server with published game UDP traffic and durable world storage. An operator can join from Steam, stop the server cleanly and recover saved progress after recreating the container. |
| G-2 | Cluster integration | Compose and K3s use the same game image with private checker access, the assigned UDP endpoint, and per-server world storage. Startup, readiness and graceful stop work with existing cluster contracts. |
| G-3 | Portable releases | Build amd64 and arm64 on native Linux runners, record the source revision, and publish a versioned image that users can pull. Keep the game build and world data out of the OCI image. |
| G-4 | Rust launcher | The launcher, its tests and the image contain no Python. Deployed workloads switch only after live acceptance. |

## Status

- G-3 and the source part of G-4 are complete with v0.1.0.
- G-2 works for static K3s servers since astroctl 0.10.0. [Cluster #49](https://github.com/astroneer-cluster/astroneeer-cluster/issues/49) covers new API registrations. The [ARM64 record](https://github.com/astroneer-cluster/astroneeer-cluster/blob/main/docs/verification/arm64-orbstack.md) distinguishes the released image tests from Steam play with a separate local build.
- G-1 is built and tested with fixtures. [#5](https://github.com/astroneer-cluster/astro-game-server/issues/5) closed on K3s operator confirmation. [#23](https://github.com/astroneer-cluster/astro-game-server/issues/23) tracks standalone Compose. Record server startup and persistence separately from a Steam player joining and seeing saved progress.

The [SPEC](SPEC.md) describes the current runtime.
