# astro-game-server Development Guidelines

This repository owns the Astroneer game launcher, standalone Docker setup, and game image. Its Git remote is `git@github.com:astroneer-cluster/astro-game-server.git`. Manage issues, commits, and pull requests for the launcher in this repository.

## Trunk-Based Development

Use `main` as the trunk, start short-lived topic branches from current `main`, and integrate small changes after independent review and the applicable checks. Coordinate the integration order with the orchestrator so each intermediate state works for existing deployments.

## Delivery Workflow

1. Agree on the scope and acceptance criteria. Record expected behavior and dependencies in the owning SPEC.
2. Register a GitHub issue in the owning repository before implementation. Link the parent orchestrator issue for cross-repository work.
3. Implement on a topic branch. Use TDD for behavior changes and Tidy First to separate cleanup from behavior. Preserve unrelated work.
4. Open a PR against `main` with the issue, SPEC, verification evidence, and integration limits. Obtain independent review, address blocking findings and merge after applicable approvals and CI.

Track active work on the [Astroneer Cluster board](https://github.com/orgs/astroneer-cluster/projects/3/views/1). Record the next action and dependencies, use `Refs` for partial work, and close the issue after its acceptance criteria are verified. Record the merged PR and confirm the board status. Keep publication and deployment within the requested scope.

## Repository Work and Verification

Read [PRD](docs/PRD.md), [SPEC](docs/SPEC.md) and, for migration work, [Rust migration](docs/rust-migration.md). In the parent workspace, also read the root `AGENTS.md` and the relevant `astroneeer-cluster/docs/SPEC.md` sections.

- Follow the `astro-api` Rust structure. Keep CLI argument parsing in `src/main.rs` and crate entry points in `src/lib.rs`. Use domain modules for pure rules, adapters for filesystem, Steam, Wine, PlayFab and console I/O, and application modules for orchestration when it grows beyond a single adapter call.
- Keep dependencies small and lock their versions. Make errors identify the failing stage and show the local path when useful. Keep world data, credentials, RCON passwords, and notification secrets out of version control and logs.
- Preserve the same image contract for standalone Docker and cluster workloads. Coordinate image, start or stop command, UDP, RCON, and volume contract changes with the orchestrator and cluster repository before changing consumers. Preserve existing saves and approved workload revisions during a cutover.
- For a release request such as “릴리즈해주세요”, use the [astro-game-server-release skill](.agents/skills/astro-game-server-release/SKILL.md) for the versioned GHCR image and GitHub Release notes.
- For runtime or image work, use the repository's [astro-game-server-runtime skill](.agents/skills/astro-game-server-runtime/SKILL.md).
- For Rust, run `cargo fmt --check`, `cargo test --locked`, and `cargo clippy --all-targets --locked -- -D warnings`. Use native Linux amd64 and arm64 jobs for the game image.
- Keep the game checkout and shipped image free of Python sources, packaging and interpreter dependencies. Test against temporary game fixtures and isolated volumes. Run both Docker verification scripts from the [README](README.md#build-and-verify).
- Report source checks, actual image builds, simulated startup and shutdown, and live Steam entry and save recovery as separate results.
