"""Keep the original command line used by Compose, K3s and standalone installs."""

import sys
from pathlib import Path


if __name__ == "__main__":
    if not getattr(sys, "frozen", False):
        sys.path.insert(0, str(Path(__file__).resolve().parent / "src"))

    from astro_game_server.cli import main

    raise SystemExit(main())
