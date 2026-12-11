# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Plugin settings (JSON file, never a password) and the optional OS keyring."""

from __future__ import annotations

import json
import os
import sys
from dataclasses import asdict, dataclass, fields
from typing import Optional

from . import PLUGIN_ID

KEYRING_SERVICE = "ElageR-KiCad"


def default_workspace() -> str:
    return os.path.join(os.path.expanduser("~"), "ElageR-Projekte")


def config_dir() -> str:
    """Per-user settings folder, independent of the KiCad version."""
    override = os.environ.get("ELAGER_KICAD_CONFIG_DIR")
    if override:
        return override
    if sys.platform.startswith("win"):
        base = os.environ.get("APPDATA") or os.path.expanduser("~")
        return os.path.join(base, "ElageR-KiCad")
    if sys.platform == "darwin":
        return os.path.expanduser("~/Library/Application Support/ElageR-KiCad")
    base = os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config")
    return os.path.join(base, "elager-kicad")


@dataclass
class Settings:
    server_url: str = ""
    username: str = ""
    workspace: str = ""
    ca_file: str = ""
    verify_tls: bool = True
    sync_prl: bool = False
    remember_password: bool = False

    def workspace_dir(self) -> str:
        return os.path.expanduser(self.workspace) if self.workspace else default_workspace()


def settings_path() -> str:
    return os.path.join(config_dir(), "settings.json")


def load_settings() -> Settings:
    try:
        with open(settings_path(), "r", encoding="utf-8") as f:
            raw = json.load(f)
    except (OSError, ValueError):
        return Settings()
    known = {f.name for f in fields(Settings)}
    s = Settings(**{k: v for k, v in raw.items() if k in known})
    return s


def save_settings(s: Settings) -> None:
    d = config_dir()
    os.makedirs(d, exist_ok=True)
    tmp = settings_path() + ".tmp"
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(asdict(s), f, indent=2, ensure_ascii=False)
    os.replace(tmp, settings_path())


# ---------------------------------------------------------------- keyring


def _keyring():
    try:
        import keyring  # type: ignore
        from keyring.backends import fail  # type: ignore

        if isinstance(keyring.get_keyring(), fail.Keyring):
            return None
        return keyring
    except Exception:  # noqa: BLE001 – any import or backend problem means: no keyring
        return None


def keyring_available() -> bool:
    return _keyring() is not None


def _account(s: Settings) -> str:
    return f"{s.username}@{s.server_url.rstrip('/')}"


def stored_password(s: Settings) -> Optional[str]:
    kr = _keyring()
    if kr is None or not s.remember_password or not s.username:
        return None
    try:
        return kr.get_password(KEYRING_SERVICE, _account(s))
    except Exception:  # noqa: BLE001
        return None


def store_password(s: Settings, password: str) -> bool:
    kr = _keyring()
    if kr is None:
        return False
    try:
        kr.set_password(KEYRING_SERVICE, _account(s), password)
        return True
    except Exception:  # noqa: BLE001
        return False


def forget_password(s: Settings) -> None:
    kr = _keyring()
    if kr is None:
        return
    try:
        kr.delete_password(KEYRING_SERVICE, _account(s))
    except Exception:  # noqa: BLE001
        pass


__all__ = [
    "PLUGIN_ID",
    "Settings",
    "load_settings",
    "save_settings",
    "settings_path",
    "default_workspace",
    "keyring_available",
    "stored_password",
    "store_password",
    "forget_password",
]
