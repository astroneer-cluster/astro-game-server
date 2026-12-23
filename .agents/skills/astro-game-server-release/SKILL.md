---
name: astro-game-server-release
description: Use when the user requests a new or resumed astro-game-server release, including “릴리즈해주세요”, “릴리스해 주세요”, or “astro-game-server 릴리즈 마무리해주세요”. Applies to the Astroneer game Docker package and its GitHub Release.
---

# Release Astro Game Server

A release request includes pushing the versioned Docker image through [GitHub Actions](../../../.github/workflows/image.yml) and publishing operator-facing GitHub Release notes. A question, a dry run, or a request to edit this skill authorizes no publication. For an image-only request use the manual workflow on `main` and report its `sha-<full commit>` tag. Keep deployment separate.

## Choose the target

- Source and GitHub Release repository `astroneer-cluster/astro-game-server`. Docker repository `ghcr.io/astroneer-cluster/astroneer-game-server`. Pass the source repository explicitly to `gh`.
- Follow [AGENTS.md](../../../AGENTS.md) and the [publication contract](../../../docs/SPEC.md#image-publication). Check the working tree and origin, fetch main and tags, and use the reviewed `origin/main` commit. Preserve local edits. Verify the Rust and native image checks for that commit. Track the release in the owning issue.
- Honor an explicit version. Otherwise resume a release in progress for this commit. For a new version use `v` plus the [Cargo version](../../../Cargo.toml) if it exceeds previous releases. If already released and main has advanced, increment the latest stable patch unless the changes call for a different version. Report a material version ambiguity before tagging. If this commit is already released, verify and return the existing release.

## Publish or resume

| Observed state | Action |
| --- | --- |
| New version | Confirm the tag, image and release are unused. Create an annotated tag on the verified commit and push only that ref. |
| Tag exists for the intended commit | Find the matching tag push run by tag and commit. Wait for it or investigate the failure. Retry failed jobs only after resolving the cause and checking the image state. |
| Matching versioned image exists | Verify its revision, digest and platforms. Resume missing notes without rebuilding. |
| Conflicting commit, image or release | Stop and report the conflict. Never force a tag, overwrite an existing release or treat a permission error as absence. |

Example for a new release from the game checkout, with `tag` and `sha` already verified.

```sh
repo=astroneer-cluster/astro-game-server
git tag -a "$tag" "$sha" -m "Astroneer Game Server $tag"
git push origin "refs/tags/$tag"
gh run list -R "$repo" --workflow image.yml --event push --commit "$sha" --json databaseId,headBranch,headSha,status,conclusion
```

Select the run whose `headBranch` equals the tag. Use `gh run watch RUN_ID -R "$repo" --exit-status`. Check both native uploads and the publish job. A skipped publish or an intermediate `build-*` tag is insufficient. Verify the published index with `docker buildx imagetools inspect` or the registry API. Match the workflow digest and source revision and verify Linux amd64 and arm64. Test an anonymous pull using a clean Docker config. If access is restricted, state that clearly and leave public verification open. Never publish success notes for a missing or mismatched image.

## Publish notes

Inspect changes since the previous release and merged PRs. Write GitHub Release notes in English, even when the request is in Korean. Include the version, user-visible changes, upgrade or storage considerations, exact tagged and digest-pinned pull commands, platforms, source and workflow links, checks and known limitations in Markdown. Distinguish simulated saves from live Steam play. Omit secrets.

Use `gh release create "$tag" -R "$repo" --verify-tag --title "Astroneer Game Server $tag" --notes-file "$notes"` with the prepared file. Add `--prerelease` for a prerelease. Preserve existing authored notes when resuming. Verify the published body and URL using `gh release view`. Record the release, digest, workflow and remaining gates in the issue and project. Return the release URL, image and pull result.
