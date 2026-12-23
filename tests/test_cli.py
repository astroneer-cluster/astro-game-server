import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import tomli

from astro_game_server import cli


class CliTest(unittest.TestCase):
    def test_genconfig_preserves_explicit_values_without_initializing_wine(self):
        with tempfile.TemporaryDirectory() as directory:
            config = Path(directory) / "launcher.toml"
            config.write_text("[launcher]\nAutoUpdateServer = false\nWrapperPath = 'box64'\n")

            with patch.object(cli, "AstroTuxLauncher") as launcher:
                self.assertEqual(cli.main(["genconfig", "-c", str(config)]), 0)

            launcher.assert_not_called()
            with config.open("rb") as stream:
                settings = tomli.load(stream)["launcher"]
            self.assertFalse(settings["AutoUpdateServer"])
            self.assertEqual(settings["WrapperPath"], "box64")
            self.assertEqual(settings["AstroServerPath"], "AstroneerServer")
