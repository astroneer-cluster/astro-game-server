#!/usr/bin/env bash
# Server-side smoke test with a disposable Compose project on the CI runner.
set -euo pipefail
[ "${GITHUB_ACTIONS:-}" = true ] && [ "${RUNNER_ENVIRONMENT:-}" = github-hosted ] || exit 1
export COMPOSE_PROJECT_NAME="astro-standalone-$GITHUB_RUN_ID"
export ASTRO_IMAGE=astroneer-game-server:ci ASTRO_PORT=29777
docker image inspect "$ASTRO_IMAGE" --format 'Candidate image {{.Id}}'
docker compose config --format json | jq -e '
  .services.game.ports | length == 1 and .[0].protocol == "udp" and
  .[0].published == "29777" and .[0].target == 29777' >/dev/null
trap 'docker compose down -v --timeout 120' EXIT

start() {
    docker compose up -d --no-build --force-recreate game
    container=$(docker compose ps -q game)
    [ -n "$container" ]
    docker port "$container" "$ASTRO_PORT/udp"
    for _ in {1..180}; do
        [ "$(docker inspect --format '{{.State.Running}}' "$container")" = true ] || break
        if docker logs "$container" 2>&1 | grep -F 'Dedicated Server ready' >/dev/null; then
            docker exec "$container" sh -ec '
                cd /astrotux/AstroneerServer
                astro-game-launcher preflight .
                grep -iE "^Port=29777[[:space:]]*$" Astro/Saved/Config/WindowsServer/Engine.ini
            '
            return 0
        fi
        sleep 5
    done
    docker inspect --format 'Container state {{.State.Status}}, exit code {{.State.ExitCode}}' "$container"
    docker logs "$container" 2>&1 | grep -E '^(Error:|Caused by:|    [0-9]+:|    (Steam|PlayFab|Wine|process|read|initialize|check)|Astroneer dedicated server |PlayFab registered|Dedicated Server ready)' | tail -15 || true
    echo 'Game exited or failed to become ready within 900 seconds' >&2
    return 1
}
stop() {
    local begin=$SECONDS
    docker compose stop game
    [ "$(docker inspect --format '{{.State.ExitCode}}' "$container")" = 0 ]
    [ "$((SECONDS - begin))" -le 120 ]
    echo "Stopped in $((SECONDS - begin)) seconds"
}
start
first=$container
volume=$(docker inspect --format '{{range .Mounts}}{{if eq .Destination "/astrotux/AstroneerServer"}}{{.Name}}{{end}}{{end}}' "$first")
[ "$volume" = "${COMPOSE_PROJECT_NAME}_server" ]
stop
saved=/astrotux/AstroneerServer/Astro/Saved
docker run --rm --network none -v "$volume:/data:ro" --entrypoint sh "$ASTRO_IMAGE" -ec '
    cd /data/Astro/Saved
    find SaveGames -type f -name "*.savegame" -size +0c -exec sha256sum {} + | sort
' > "$RUNNER_TEMP/saves"
test -s "$RUNNER_TEMP/saves"
docker run --rm --network none -v "$volume:/data:ro" --entrypoint sh "$ASTRO_IMAGE" -ec '
    cd /data/Astro/Saved
    sha256sum Config/WindowsServer/Engine.ini Config/WindowsServer/AstroServerSettings.ini
' > "$RUNNER_TEMP/settings"
docker compose rm -f game
start
[ "$first" != "$container" ]
docker exec -i "$container" sh -ec "cd $saved && sha256sum -c -" < "$RUNNER_TEMP/saves"
docker exec -i "$container" sh -ec "cd $saved && sha256sum -c -" < "$RUNNER_TEMP/settings"
stop
echo 'Standalone server registration and retained saves checked. Steam player entry remains a separate test.'
