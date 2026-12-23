#!/bin/bash
# Exercise tag retries and failures without contacting a registry.
set -euo pipefail
cd "$(dirname "$0")/.."
export IMAGE=ghcr.io/astroneer-cluster/astroneer-game-server TAG=v0.1.0
export GITHUB_RUN_ID=17 GITHUB_SHA=abc123
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export RUNNER_TEMP="$tmp" GITHUB_STEP_SUMMARY="$tmp/summary"
digest="sha256:$(printf '%064d' 1)"
arm="sha256:$(printf '%064d' 2)"
amd="sha256:$(printf '%064d' 3)"

docker() {
    case "$1 $2 ${3:-}" in
        "buildx imagetools inspect")
            if [[ "$4" == --raw ]]; then
                printf '{"manifests":[{"digest":"%s","platform":{"os":"linux","architecture":"amd64"}}' "$amd"
                if [[ $scenario != incomplete ]]; then
                    printf ',{"digest":"%s","platform":{"os":"linux","architecture":"arm64"}}' "$arm"
                fi
                echo ']}'
            elif [[ "$scenario" == denied ]]; then
                echo 'access denied' >&2
                return 1
            elif [[ "$scenario" == new && ! -e "$tmp/created" ]]; then
                echo "ERROR: $IMAGE:$TAG: not found" >&2
                return 1
            else
                echo "Digest: $digest"
            fi ;;
        "buildx imagetools create")
            echo create >> "$tmp/created" ;;
        "pull --platform linux/"*) ;;
        "image inspect --format")
            if [[ "$scenario" == conflict && "${!#}" == "$IMAGE@$arm" ]]; then
                echo other
            else
                echo "$GITHUB_SHA"
            fi ;;
        "--config "*)
            [[ "$scenario" != private ]] ;;
        *) echo "Unexpected Docker command $*" >&2; return 9 ;;
    esac
}

for scenario in existing new conflict denied incomplete private; do
    rm -f "$tmp/created" "$tmp/summary"
    set +e
    ( source docker/publish-image.sh ) > "$tmp/log" 2>&1
    result=$?
    set -e
    case $scenario in
        denied|conflict|incomplete) [[ $result != 0 && ! -f "$tmp/created" ]] ;;
        *)
            if [[ $result != 0 ]]; then cat "$tmp/log"; exit 1; fi
            grep -Fq "$IMAGE@$digest" "$tmp/summary"
            if [[ $scenario == new ]]; then
                [[ $(wc -l < "$tmp/created") == 1 ]]
            else
                [[ ! -f "$tmp/created" ]]
            fi
            if [[ $scenario == private ]]; then grep -Fq '::warning::' "$tmp/log"; fi ;;
    esac
    echo "PASS $scenario"
done
