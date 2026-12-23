"""Command line parsing and dispatch for Astro Game Server."""

import argparse
import signal
import sys
import traceback
from enum import Enum
from os import path

from pansi import ansi

from .config import LauncherConfig
from .launcher import LOGGER, AstroTuxLauncher
from .utils.interface import EnumStoreAction
from .utils.misc import CONTROL_CODES_SUPPORTED, LAUNCHER_VERSION
from .utils.termutils import set_window_title


BANNER_LOGO = f"""{ansi.weight.bold}
    {ansi.BLUE}___         __           {ansi.YELLOW}______
   {ansi.BLUE}/   |  _____/ /__________{ansi.YELLOW}/_  __/_  ___  __
  {ansi.BLUE}/ /| | / ___/ __/ ___/ __ \\{ansi.YELLOW}/ / / / / / |/_/
 {ansi.BLUE}/ ___ |(__  ) /_/ /  / /_/ {ansi.YELLOW}/ / / /_/ />  <
{ansi.BLUE}/_/  |_/____/\\__/_/   \\____{ansi.YELLOW}/_/  \\__,_/_/|_|  {ansi.reset}
"""
BANNER_SUBTITLE = "L a u n c h e r".center(45)

BANNER_TEXT="Unofficial Astroneer Dedicated Server Launcher for Linux"


#
#   Constants
#

NAME = "AstroTuxLauncher"

HELP_COMMAND = f"""What {NAME} should do

    - install: Installs the Astroneer Dedicated Server using DepotDownloader
    - start: Starts the installed dedicated server
    - update: Updates the Astroneer Dedicated Server using DepotDownloader
"""

class LauncherCommand(Enum):
    """ Represents the command passed to the launcher """

    START = "start"
    INSTALL = "install"
    UPDATE = "update"
    GENCONFIG = "genconfig"



def main(argv=None):
    # Exit directly, if python version below 3.9 is discovered
    if (sys.version_info.major < 3) or ((sys.version_info.major == 3) and (sys.version_info.minor < 9)):
        print()
        print("ERROR:   AstroTuxLauncher needs at least Python 3.9 to run properly!")
        print(f"        You are currently running version {sys.version_info.major}.{sys.version_info.minor}.{sys.version_info.micro}.")
        print()
        return 1

    # Parse command line arguments
    parser = argparse.ArgumentParser()
    parser.add_argument("command", type=LauncherCommand, action=EnumStoreAction, help=HELP_COMMAND)
    parser.add_argument("-c", "--config_path", help="The location of the configuration file (default: %(default)s)", type=str, dest="config_path", default="launcher.toml")
    parser.add_argument("-p", "--astro_path", help="The path of the Astroneer Dedicated Server installation (default: %(default)s)", dest="astro_path", default=None)
    parser.add_argument("-d", "--depotdl_exec", help="The path to an existing DepotDownloader executable (default: %(default)s)", dest="depotdl_exec", default=None)
    parser.add_argument("-l", "--log_debug", help="Also log debug messages (Overrules config option)", action='store_true', dest="log_debug", default=False)

    args = parser.parse_args(argv)


    # Set terminal window title
    if CONTROL_CODES_SUPPORTED is None:
        set_window_title(f"{NAME} - Unofficial Astroneer Dedicated Server Launcher for Linux")

    # Print Banner
    print(BANNER_LOGO, end="")
    print(BANNER_SUBTITLE)
    print("")
    print(BANNER_TEXT)
    print(f"v{LAUNCHER_VERSION}")
    print("Fork by birdhimself: https://github.com/birdhimself/AstroTuxLauncher")
    print("")

    if args.command == LauncherCommand.GENCONFIG:
        print("Generating config and exiting...")
        LauncherConfig.ensure_toml_config(path.abspath(args.config_path))
        return 0

    try:
        launcher = AstroTuxLauncher(args.config_path, args.astro_path, args.depotdl_exec, force_debug_log=args.log_debug)
    except KeyboardInterrupt:
        print("Quitting... (requested by user)")
        return 0
    except Exception as e:
        print(f"Error while initializing launcher on line {sys.exc_info()[-1].tb_lineno}: {type(e).__name__}: {e}")
        print(traceback.format_exc())
        print("Quitting...")
        return 1

    signal.signal(signal.SIGINT, launcher.user_exit)

    if CONTROL_CODES_SUPPORTED is False:
        LOGGER.debug("ANSI escape codes except color codes are disabled")

    LOGGER.debug(f"CLI Command: {args.command.value}")

    if args.command == LauncherCommand.INSTALL:
        LOGGER.info("Installing Astroneer Dedicated Server...")
        try:
            launcher.update_server()
        except Exception as e:
            LOGGER.critical(f"Error while installing server on line {sys.exc_info()[-1].tb_lineno}: {type(e).__name__}: {e}")
            LOGGER.error(traceback.format_exc())
            return 1
    elif args.command == LauncherCommand.UPDATE:
        LOGGER.info("Checking for available updates to the Astroneer Dedicated Server...")

        try:
            launcher.check_server_update(force_update=True)
        except Exception as e:
            LOGGER.critical(f"Error while updating server on line {sys.exc_info()[-1].tb_lineno}: {type(e).__name__}: {e}")
            LOGGER.error(traceback.format_exc())
            return 1
    elif args.command == LauncherCommand.START:
        try:
            launcher.start_server()
        except Exception:
            if launcher.dedicatedserver:
                launcher.dedicatedserver.kill()

            raise

    LOGGER.info("Goodbye!")
    return 0
