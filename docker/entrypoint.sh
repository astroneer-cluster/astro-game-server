#!/bin/bash
set -euo pipefail

cd /astrotux
source ./venv/bin/activate

if (( $# > 0 )); then
    exec python3 AstroTuxLauncher.py "$@"
fi

# The static and provisioned K3s templates use this invocation without arguments.
build_dir=$(python3 - <<'PY'
from pathlib import Path

import tomli
import tomli_w

path = Path("launcher.toml")
config = tomli.loads(path.read_text(encoding="utf-8")) if path.exists() else {}
launcher = config.setdefault("launcher", {})
launcher.setdefault("AutoUpdateServer", False)
launcher["OverrideWinePath"] = "/opt/wine/bin/wine"
box64 = Path("/usr/local/bin/box64")
if not launcher.get("WrapperPath") and box64.is_file():
    launcher["WrapperPath"] = str(box64)
path.write_text(tomli_w.dumps(config), encoding="utf-8")
print(launcher.get("AstroServerPath", "AstroneerServer"))
PY
)
if [[ ! -s "$build_dir/AstroServer.exe" || ! -s "$build_dir/build.version" ]]; then
    python3 AstroTuxLauncher.py install
fi

# Keep the launcher's exact argv and parent process for the K3s preStop hook.
python3 AstroTuxLauncher.py start
