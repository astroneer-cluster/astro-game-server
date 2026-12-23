#!/bin/bash
# Called by the tag-serialized publication job after both uploads.
set -euo pipefail
ref="$IMAGE:$TAG"
report="$RUNNER_TEMP/manifest.txt"
error="$RUNNER_TEMP/inspect-error"
if ! docker buildx imagetools inspect "$ref" >"$report" 2>"$error"; then
    # Fail closed on registry, network and credential errors.
    if ! grep -Fq "$ref: not found" "$error"; then
        cat "$error" >&2
        exit 1
    fi
    candidate="$IMAGE:build-$GITHUB_RUN_ID"
    docker buildx imagetools create --tag "$ref" "$candidate-amd64" "$candidate-arm64"
    docker buildx imagetools inspect "$ref" >"$report"
fi

cat "$report"
digest=$(awk '$1 == "Digest:" { print $2; exit }' "$report")
[[ "$digest" =~ ^sha256:[0-9a-f]{64}$ ]]
index=$(docker buildx imagetools inspect --raw "$IMAGE@$digest")
jq -e '[.manifests[].platform | select(.os != "unknown") | .os + "/" + .architecture] |
    sort == ["linux/amd64", "linux/arm64"]' <<< "$index"

for arch in amd64 arm64; do
    child=$(jq -er --arg arch "$arch" '.manifests[] |
        select(.platform.os == "linux" and .platform.architecture == $arch) | .digest' <<< "$index")
    [[ "$child" =~ ^sha256:[0-9a-f]{64}$ ]]
    docker pull --platform "linux/$arch" "$IMAGE@$child"
    revision=$(docker image inspect --format '{{index .Config.Labels "org.opencontainers.image.revision"}}' "$IMAGE@$child")
    if [[ "$revision" != "$GITHUB_SHA" ]]; then
        echo "::error::$ref ($arch) belongs to a different commit. Preserving the existing tag."
        exit 1
    fi
done

printf 'Verified `%s` from `%s` for Linux amd64 and arm64.\n\n' "$ref" "$GITHUB_SHA" >> "$GITHUB_STEP_SUMMARY"
printf '`docker pull %s@%s`\n' "$IMAGE" "$digest" | tee -a "$GITHUB_STEP_SUMMARY"
if docker --config "$(mktemp -d)" pull "$IMAGE@$digest"; then
    echo 'Anonymous pull succeeded.' | tee -a "$GITHUB_STEP_SUMMARY"
else
    echo '::warning::Anonymous pull failed. Check package visibility and registry access.'
    echo 'Anonymous pull remains unverified.' >> "$GITHUB_STEP_SUMMARY"
fi
