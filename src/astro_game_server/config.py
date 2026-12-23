"""TOML configuration and defaults for the launcher."""

import sys
from dataclasses import dataclass, field
from enum import Enum
from os import path
from typing import List, Optional

import tomli_w
from dataclasses_json import config, dataclass_json

from .utils import interface
from .utils.misc import ExcludeIfNone

if sys.version_info >= (3, 11):
    import tomllib as tomli
else:
    import tomli


class NotificationMethod(Enum):
    """ Represents, which notification method should be used """

    NONE = ""
    NTFY = "ntfy"
    DISCORD = "discord"

@dataclass
class DiscordConfig:
    webhookURL: str = None

@dataclass
class NTFYConfig:
    topic: str = None
    serverURL: str = "https://ntfy.sh"

@dataclass
class NotificationConfig:
    method: NotificationMethod = NotificationMethod.NONE
    name: str = "Astroneer Dedicated Server"
    EventWhitelist: List[interface.EventType] = field(default_factory=lambda: [e for e in interface.EventType])

    discord: Optional[DiscordConfig] = field(metadata=config(exclude=ExcludeIfNone), default=None)
    ntfy: Optional[NTFYConfig] = field(metadata=config(exclude=ExcludeIfNone), default=None)

@dataclass
class StatusConfig:
    SendStatus: bool = False    # Wether to send status updates
    Interval: int = 120         # Interval in which to send status updates
    EndpointURL: str = ""       # URL to send status updates as GET requests to

@dataclass_json
@dataclass
class LauncherConfig:
    AutoUpdateServer: bool = True   # Wether to automatically install/update the Astroneer DS at start if update is available

    CheckNetwork: bool = True       # Wether to perform a network check before starting the Astroneer DS
    OverwritePublicIP: bool = False # Wether to overwrite the PublicIP DS config option with the fetched public IP

    # Settings related to notifications
    notifications: NotificationConfig = field(default_factory=NotificationConfig)    # Configuration for notifications

    # Settings related to sending status updates
    status: StatusConfig = field(default_factory=StatusConfig)

    LogDebugMessages: bool = False  # Wether the the console and log file should include log messages with level logging.DEBUG

    AstroServerPath: str = "AstroneerServer"    # The path, where the Astroneer DS installation should reside
    OverrideWinePath: str = ""                  # Path to wine executable, only used, if set
    WinePrefixPath: str = "winepfx"             # The path, where the Wine prefix should be stored
    WineBootTimeout: int = 30                   # The time (in seconds) that Wine will wait when running *Wineboot* before it times out
    LogPath: str = "logs"                       # The path where logs should be saved

    PlayfabAPIInterval: int = 2                 # Time to wait between Playfab API requests
    ServerStatusInterval: float = 3             # Time to wait between Server Status checks

    DisableEncryption: bool = False             # Wether to disable encryption for the Astroneer DS. CURRENTLY REQUIRED TO BE "True" FOR HOSTING ON LINUX

    WrapperPath: str = ""                       # Optional wrapper to run Wine with (e.g. box64)

    @staticmethod
    def ensure_toml_config(config_path):
        """
            Reads the launcher configuration and fist creates the config file if not present, populated with the default values
        """

        config = None

        if path.exists(config_path):
            # If config file exists, read it into a config object
            if not path.isfile(config_path):
                raise ValueError("Specified config path doesn't point to a file!")

            with open(config_path, "rb") as tf:
                toml_dict = tomli.load(tf)

            # If no "launcher" section is present in the file, create it as empty
            if not ("launcher" in toml_dict.keys()):
                toml_dict = {"launcher": {}}

            config = LauncherConfig.from_dict(toml_dict["launcher"])

        else:
            # If config file is not present, create directories and default config
            if not path.exists(path.dirname(config_path)):
                os.makedirs(path.dirname(config_path))

            config = LauncherConfig()

        # Write config back to file to add missing entried and remove superflous ones
        # In the case of the file not existing prior, it will be created
        config_dict = {"launcher": config.to_dict(encode_json=True)}

        with open(config_path, "wb") as tf:
            tomli_w.dump(config_dict, tf)

        return config
