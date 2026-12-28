#!/bin/bash
set -euo pipefail
image=$1
fixture=$(mktemp -d)
volume=$(docker volume create)
container=
cleanup() {
    if [[ -n "$container" ]]; then
        docker logs "$container" || true
        docker rm -f "$container" >/dev/null
    fi
    docker volume rm "$volume" >/dev/null
    rm -rf -- "$fixture"
}
trap cleanup EXIT

cp target/debug/examples/fixture "$fixture/peer"
openssl req -x509 -newkey rsa:2048 -nodes -subj '/CN=fixture CA' -days 1 \
    -keyout "$fixture/ca.key" -out "$fixture/ca.pem" 2>/dev/null
openssl req -newkey rsa:2048 -nodes -subj '/CN=5ea1.playfabapi.com' \
    -keyout "$fixture/server.key" -out "$fixture/request" 2>/dev/null
openssl x509 -req -in "$fixture/request" -CA "$fixture/ca.pem" -CAkey "$fixture/ca.key" \
    -CAcreateserial -days 1 -extfile <(printf 'subjectAltName=DNS:5ea1.playfabapi.com\n') \
    -outform DER -out "$fixture/cert.der"
openssl pkcs8 -topk8 -nocrypt -in "$fixture/server.key" -outform DER -out "$fixture/key.der"
rm "$fixture/ca.key" "$fixture/server.key"
cat > "$fixture/launcher.toml" <<'TOML'
[launcher]
AutoUpdateServer = false
CheckNetwork = false
WinePrefixPath = "/tmp/winepfx"
LogPath = "/tmp/logs"
OverrideWinePath = "/fixture/wine"
TOML

cat > "$fixture/wine" <<'SH'
#!/bin/bash
set -eu
if [[ $1 == wineboot ]]; then
    /fixture/peer playfab &
    for attempt in {1..100}; do
        [[ -f /tmp/ready ]] && exit 0
        sleep 0.02
    done
    exit 1
fi
exec /fixture/peer "$@"
SH
cat > "$fixture/depot" <<'SH'
#!/bin/bash
set -eu
[[ "$*" == '-app 728470 -os windows -dir /astrotux/AstroneerServer -validate' ]]
cd "$6"
[[ ! -e AstroServer.exe ]]
printf 'fixture\n' > AstroServer.exe
printf '1.47.12.0-DS-SHP\n' > build.version
SH
chmod +x "$fixture/wine" "$fixture/depot"

build=/astrotux/AstroneerServer
start() {
    container=$(docker run -d --network none --add-host 5ea1.playfabapi.com:127.0.0.1 \
        -e SSL_CERT_FILE=/fixture/ca.pem -e ASTRO_PUBLIC_IP=192.0.2.3 -e FIXTURE_PORT="$port" \
        -v "$fixture:/fixture:ro" -v "$fixture/launcher.toml:/astrotux/launcher.toml:ro" \
        -v "$fixture/depot:/astrotux/libs/depotdownloader:ro" "$@")
    for attempt in {1..45}; do
        [[ $(docker inspect -f '{{.State.Running}}' "$container") == true ]] || break
        if docker logs "$container" 2>&1 | grep -F "$expected"; then
            return
        fi
        sleep 1
    done
    return 1
}
stop() {
    docker stop --signal "$1" --timeout 15 "$container" >/dev/null
    [[ $(docker wait "$container") == 0 ]]
    docker logs "$container" 2>&1 | grep -F 'fixture saved'
    docker rm "$container" >/dev/null
    container=
}

# Default CMD installs into a named volume. Require registration through local HTTPS.
port=8777
expected='Dedicated Server ready'
start -v "$volume:$build" "$image"
stop SIGTERM
expected='fixture restored'
start -v "$volume:$build" "$image"
stop SIGINT

# Cluster-style nested writable Saved mount, read-only binaries and config.
mkdir -p "$fixture/build/Astro/Saved" "$fixture/saved"
printf 'fixture\n' > "$fixture/build/AstroServer.exe"
printf '1.47.12.0-DS-SHP\n' > "$fixture/build/build.version"
port=29001
prepared=(--user "$(id -u):$(id -g)" -e HOME=/tmp -e ASTRO_PORT="$port"
    -v "$fixture/build:$build:ro" -v "$fixture/saved:$build/Astro/Saved")
expected='Dedicated Server ready'
start "${prepared[@]}" "$image" start -d /no-downloader
stop SIGINT
test -s "$fixture/saved/SaveGames/fixture.savegame"
test ! -e "$fixture/build/Astro/Saved/Config"

# Keep the build, credentials and writable world identical. The TLS peer still
# starts on 127.0.0.1, but the launcher can no longer reach it.
cp "$fixture/saved/SaveGames/fixture.savegame" "$fixture/before"
container=$(docker run -d --network none --add-host 5ea1.playfabapi.com:127.0.0.2 \
    -e SSL_CERT_FILE=/fixture/ca.pem -e ASTRO_PUBLIC_IP=192.0.2.3 -e FIXTURE_PORT="$port" \
    -v "$fixture:/fixture:ro" -v "$fixture/launcher.toml:/astrotux/launcher.toml:ro" \
    "${prepared[@]}" "$image" start -d /no-downloader)
[[ $(timeout 30 docker wait "$container") == 1 ]]
output=$(docker logs "$container" 2>&1)
grep -F 'check PlayFab health' <<< "$output"
[[ "$output" != *'fixture running'* && "$output" != *'fixture restored'* ]]
cmp "$fixture/before" "$fixture/saved/SaveGames/fixture.savegame"
docker rm "$container" >/dev/null
container=

expected='fixture restored'
start "${prepared[@]}" "$image" start -d /no-downloader
stop SIGTERM
