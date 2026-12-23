import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

from src.astro_game_server import launcher


class PreparedBuildTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.build = Path(directory.name)
        self.launcher = object.__new__(launcher.AstroTuxLauncher)
        self.launcher.config = SimpleNamespace(
            AstroServerPath=str(self.build),
            AutoUpdateServer=False,
        )
        self.launcher.update_server = Mock()

    def test_prepared_start_skips_update_service(self):
        (self.build / "AstroServer.exe").write_bytes(b"test executable")
        (self.build / "build.version").write_text("1.47.12.0-DS-SHP\n")

        with patch.object(launcher, "get_request") as request:
            self.launcher.check_server_update()

        request.assert_not_called()
        self.launcher.update_server.assert_not_called()
        self.assertEqual(launcher.read_build_version(self.build), "1.47.12.0")

    def test_incomplete_prepared_build_fails_without_install(self):
        (self.build / "AstroServer.exe").write_bytes(b"test executable")

        with (
            patch.object(launcher, "get_request") as request,
            self.assertRaisesRegex(RuntimeError, "build.version"),
        ):
            self.launcher.check_server_update()

        request.assert_not_called()
        self.launcher.update_server.assert_not_called()

    def test_invalid_version_file_is_rejected(self):
        (self.build / "AstroServer.exe").write_bytes(b"test executable")
        (self.build / "build.version").write_text("incomplete download\n")

        with (
            patch.object(launcher, "get_request") as request,
            self.assertRaisesRegex(RuntimeError, "build.version"),
        ):
            self.launcher.check_server_update()

        request.assert_not_called()

    def test_explicit_update_can_install_missing_build(self):
        self.launcher.check_server_update(force_update=True)

        self.launcher.update_server.assert_called_once_with()
