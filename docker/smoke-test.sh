#!/bin/bash
set -euo pipefail

image=${1:?usage: smoke-test.sh IMAGE}
docker run --rm --network none \
    --mount "type=bind,src=$PWD/tests,dst=/tests,readonly" \
    --entrypoint /bin/bash "$image" -ec '
        source ./venv/bin/activate
        export PYTHONPATH=/astrotux/src
        python3 -m unittest discover -s /tests -v
        python3 AstroTuxLauncher.py genconfig -c /tmp/launcher.toml
        python3 -m astro_game_server --help
        ./libs/depotdownloader -V
        if [[ $(uname -m) == aarch64 ]]; then
            /usr/local/bin/box64 /opt/wine/bin/wine --version
        else
            /opt/wine/bin/wine --version
        fi | grep -F wine-10.19
    '

# Run the K3s-style entrypoint with a launcher that only handles SIGINT.
fixture=$(mktemp -d)
container=
cleanup() {
    if [[ -n "$container" ]]; then
        docker rm -f "$container" >/dev/null
    fi
    rm -f "$fixture/AstroTuxLauncher.py" "$fixture/build/AstroServer.exe" "$fixture/build/build.version"
    rmdir "$fixture/build" "$fixture"
}
trap cleanup EXIT
mkdir "$fixture/build"
printf 'fixture\n' > "$fixture/build/AstroServer.exe"
printf '1.47.12.0-DS-SHP\n' > "$fixture/build/build.version"
cat > "$fixture/AstroTuxLauncher.py" <<'PY'
import signal
import sys

assert sys.argv[1:] == ["start"]

def stop(signum, frame):
    print("launcher stopped", flush=True)
    sys.exit(0)

signal.signal(signal.SIGINT, stop)
print("launcher started", flush=True)
while True:
    signal.pause()
PY

container=$(docker run -d --network none \
    --mount "type=bind,src=$fixture/build,dst=/astrotux/AstroneerServer,readonly" \
    --mount "type=bind,src=$fixture/AstroTuxLauncher.py,dst=/astrotux/AstroTuxLauncher.py,readonly" \
    "$image")
for attempt in {1..30}; do
    if [[ "$(docker logs "$container" 2>&1)" == *"launcher started"* ]]; then
        break
    fi
    sleep 1
done
docker logs "$container" 2>&1 | grep -F 'launcher started'
docker exec "$container" python3 -c '
import os
import signal
from pathlib import Path

children = Path("/proc/1/task/1/children").read_text().split()
launchers = [
    pid for pid in children
    if Path(f"/proc/{pid}/cmdline").read_bytes() == b"python3\0AstroTuxLauncher.py\0start\0"
]
(launcher_pid,) = launchers
os.kill(int(launcher_pid), signal.SIGINT)
'
[[ "$(timeout 10 docker wait "$container")" == 0 ]]
docker logs "$container" 2>&1 | grep -F 'launcher stopped'
