# Rust Prepared Build Preflight Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Start the Rust migration with a runnable command that validates a prepared Steam build and reports its version.

**Architecture:** Following `astro-api`, the binary parses OS-native arguments and maps results to exit codes. The library exposes a prepared-build operation, the domain parses version metadata, and a filesystem adapter validates local build files.

**Tech Stack:** Rust 1.96, edition 2024, standard library, GitHub Actions.

**Spec:** [Rust migration for Astro Game Server](../../rust-migration.md)

## Global constraints

Native Linux amd64 and arm64 checks. Use the standard library. Keep the production launcher, game image and the deployment entry points compatible during the increment.

## Review focus

Paths containing spaces must work. Missing, empty or non-regular executable files must fail. Preserve all version components when a BOM, CRLF or Steam suffix is present. Reject malformed, invalid UTF-8 and oversized metadata. Keep stdout reserved for a valid version and leave the prepared build intact.

## Task 1: Native preflight

**Files:** `Cargo.toml` defines the `astro-game-launcher` binary. `src/main.rs` dispatches the CLI. `src/lib.rs` exports the library entry point. `src/domain.rs` owns version parsing and `src/adapters.rs` owns file validation. `tests/preflight.rs` verifies the executable contract. `.github/workflows/rust.yml` runs the checks. The README describes how to call preflight.

**Interface:** `astro_game_server::validate_prepared_build(directory: &Path) -> std::io::Result<String>` produces a version or a path-specific diagnostic. The binary exposes `preflight INSTALL_DIR` with the output and exit codes in the SPEC.

- [x] Add the Cargo target and CLI tests. A prepared version with BOM, CRLF and `-DS-SHP` produces `1.47.12.0\n`. Missing or empty executable, invalid UTF-8 and long version lines fail with exit 1 and a path diagnostic. Incorrect usage exits 2.
- [x] Run `cargo test --locked --test preflight` and confirm the CLI tests identify the missing behavior. [Native Linux baseline](https://github.com/astroneer-cluster/astro-game-server/actions/runs/51317241845)
- [x] Implement the file checks and wire preflight into the CLI.
- [x] Run format, tests and Clippy with the lockfile. Run a CLI fixture from a directory with a space and verify the directory contents are unchanged.
- [x] Verify both native Linux CI jobs and obtain independent review. Record the first increment and leave the remaining Rust migration tasks open. [Reviewed PR #6](https://github.com/astroneer-cluster/astro-game-server/pull/6) · [Native CI](https://github.com/astroneer-cluster/astro-game-server/actions/runs/51318115945)
