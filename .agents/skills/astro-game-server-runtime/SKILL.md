---
name: astro-game-server-runtime
description: Implement or verify the Astro Game Server launcher, Docker image, standalone Compose setup, or Astroneer Cluster game-container integration. Use when changing the runtime entry point, prepared builds, game UDP configuration, saves, graceful shutdown, or release checks.
---

# Astro Game Server runtime

Read [runtime SPEC](../../../docs/SPEC.md) and [Rust migration](../../../docs/rust-migration.md). Keep test worlds disposable and use build fixtures when no Steam client or K3s context is available.

## Choose the affected run path

- **Standalone Docker:** Check the game's advertised port against the published UDP mapping and the port in `Engine.ini`. Run without checker, router, or API services. Verify that a writable volume holds the world and that stopping and recreating the container preserves it.
- **Cluster Compose:** Check a read-only prepared build at `/astrotux/AstroneerServer` with a writable nested `Astro/Saved` mount. Verify that startup skips Steam updates in prepared mode and that the checker can read the correct world over the existing private channel. Keep public UDP and RCON exposure distinct.
- **K3s:** Inspect the actual game/init commands and the current stop hook before changing process arguments or PID structure. Check the 120-second shutdown window and retain the world PVC. Use a new approved template revision for a changed runtime contract and verify the corresponding Direct or Playit endpoint before enabling it.

## Collect evidence

Run the repository workflow's native amd64 and arm64 jobs for Docker changes. Treat an image build, a fixture process receiving a signal, and a Steam client joining and restoring a save as three different results. For release or rollout work, record the image digest, profile, and verification evidence in the owning issue.
