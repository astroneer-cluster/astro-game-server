#!/bin/bash
set -euo pipefail
image=$1
version=${2:-10.19}
docker run --rm --network none --entrypoint /bin/bash "$image" -ec '
    ! command -v python && ! command -v python3 || exit 1
    test ! -d /astrotux/venv
    test -z "$(find /astrotux -type f \( -name "*.py" -o -name "*.pyc" -o -name "*.whl" \) -print -quit)"
    astro-game-launcher genconfig -c /tmp/launcher.toml
    test -s /tmp/launcher.toml
    ./libs/depotdownloader -V
    if [[ $(uname -m) == aarch64 ]]; then
        /usr/local/bin/box64 /opt/wine/bin/wine --version
    else
        /opt/wine/bin/wine --version
    fi | grep -F "wine-$1."
' check "$version"
for port in 8777 29777; do
    ASTRO_IMAGE= ASTRO_PORT="$port" docker compose config --format json |
        jq -e --arg port "$port" '
            (.services | length == 1) and
            (.services.game | .image == "astroneer-game-server:local" and
            .environment.ASTRO_PORT == $port and
            (.stop_grace_period | IN("2m0s", "2m", "120s")) and (.ports | length == 1) and
            .ports[0].protocol == "udp" and .ports[0].published == $port and
            .ports[0].target == ($port|tonumber) and
            .volumes[0].type == "volume" and .volumes[0].target == "/astrotux/AstroneerServer")'
done
