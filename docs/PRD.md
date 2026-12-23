# Astro Game Server Product Requirements

## Goal

Run an Astroneer dedicated server from one Linux Docker image for independent operators and for Astroneer Cluster. Keep the server build, world data, and launcher releases independently manageable.

| ID | Requirement | Acceptance criteria |
| --- | --- | --- |
| G-1 | Standalone Docker | From this repository, Compose can prepare and launch a server with published game UDP traffic and durable world storage. An operator can join from Steam, stop the server cleanly and recover saved progress after recreating the container. |
| G-2 | Cluster integration | Compose and K3s use the same game image with private checker access, the assigned UDP endpoint, and per-server world storage. Startup, readiness and graceful stop work with existing cluster contracts. |
| G-3 | Portable releases | Build amd64 and arm64 on native Linux runners, record the source revision, and publish a versioned image that users can pull. Keep the game build and world data out of the OCI image. |
| G-4 | Rust migration | Replace the Python launcher and its packaging with Rust. Build a Python-free candidate for independent and cluster use. Require live acceptance before switching deployed workloads. |

The [SPEC](SPEC.md) describes the current runtime and the [Rust migration](rust-migration.md) gives the staged acceptance criteria.
