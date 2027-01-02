#!/bin/bash
set -euo pipefail
image=$1
version=${2:-11.23}
docker run --rm --network none --entrypoint /bin/bash "$image" -ec '
    ! command -v python && ! command -v python3 || exit 1
    test ! -d /astrotux/venv
    test -z "$(find /astrotux -type f \( -name "*.py" -o -name "*.pyc" -o -name "*.whl" \) -print -quit)"
    astro-game-launcher genconfig -c /tmp/launcher.toml
    test -s /tmp/launcher.toml
    ./libs/depotdownloader -V
    wine=(/opt/wine/bin/wine)
    if [[ $(uname -m) == aarch64 ]]; then
        wine=(/usr/local/bin/box64 "${wine[@]}")
    fi
    "${wine[@]}" --version | grep -F "wine-$1."
    export WINEPREFIX=/tmp/wine-check WINEDEBUG=-all
    mkdir "$WINEPREFIX"
    set -o pipefail
    for state in fresh existing; do
        start=$(date +%s%3N)
        "${wine[@]}" wineboot 2>&1 | tee /tmp/wineboot.log
        echo "$state wineboot took $(( $(date +%s%3N) - start )) ms"
        if grep -qi freetype /tmp/wineboot.log; then
            echo "FreeType warning during $state wineboot" >&2
            exit 1
        fi
        "${wine[@]:0:${#wine[@]}-1}" /opt/wine/bin/wineserver -w
    done
    "${wine[@]}" cmd /c echo astro-wine-ready | grep -F astro-wine-ready
    "${wine[@]:0:${#wine[@]}-1}" /opt/wine/bin/wineserver -w
    test -s "$WINEPREFIX/system.reg"
' check "$version"
for port in 8777 29777; do
    ASTRO_IMAGE='' ASTRO_PORT="$port" docker compose config --format json |
        jq -e --arg port "$port" '
            (.services | length == 1) and
            (.services.game | .image == "astroneer-game-server:local" and
            .environment.ASTRO_PORT == $port and
            (.stop_grace_period | IN("2m0s", "2m", "120s")) and (.ports | length == 1) and
            .ports[0].protocol == "udp" and .ports[0].published == $port and
            .ports[0].target == ($port|tonumber) and
            .volumes[0].type == "volume" and .volumes[0].target == "/astrotux/AstroneerServer")'
done
