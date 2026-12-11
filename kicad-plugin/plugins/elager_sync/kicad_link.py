# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Talking to the running KiCad over the IPC API (kipy), and starting KiCad."""

from __future__ import annotations

import glob
import os
import shutil
import subprocess
import sys
from typing import Optional, Tuple


def connect():
    """KiCad IPC client, or None when not started by KiCad / kipy missing / KiCad not answering."""
    if not os.environ.get("KICAD_API_SOCKET"):
        return None
    try:
        from kipy import KiCad  # type: ignore

        k = KiCad(timeout_ms=5000)
        k.ping()
        return k
    except Exception:  # noqa: BLE001
        return None


def open_board(kicad):
    """The board open in the PCB editor, or None."""
    if kicad is None:
        return None
    try:
        return kicad.get_board()
    except Exception:  # noqa: BLE001
        return None


def project_of_board(board) -> Tuple[Optional[str], Optional[str]]:
    """(project folder, board file name) of the open board.

    kipy: ``board.get_project().path`` is the project *directory*
    (PROJECT::GetProjectDirectory), ``board.name`` the board file name.
    """
    if board is None:
        return None, None
    try:
        folder = board.get_project().path
        return (folder or None), board.name
    except Exception:  # noqa: BLE001
        return None, None


def save_board(board) -> bool:
    try:
        board.save()
        return True
    except Exception:  # noqa: BLE001
        return False


def revert_board(board) -> bool:
    """Reload the board from disk (after an update replaced the .kicad_pcb)."""
    try:
        board.revert()
        return True
    except Exception:  # noqa: BLE001
        return False


def find_kicad(kicad=None) -> Optional[str]:
    """Path of the KiCad project manager executable, or None."""
    if kicad is not None:
        try:
            p = kicad.get_kicad_binary_path("kicad")
            if p and os.path.isfile(p):
                return p
        except Exception:  # noqa: BLE001
            pass
    env = os.environ.get("ELAGER_KICAD_EXE")
    if env and os.path.isfile(env):
        return env
    if sys.platform.startswith("win"):
        roots = [os.environ.get(v) for v in ("ProgramFiles", "ProgramW6432", "LOCALAPPDATA")]
        cands = []
        for r in filter(None, roots):
            cands += glob.glob(os.path.join(r, "KiCad", "*", "bin", "kicad.exe"))
            cands += glob.glob(os.path.join(r, "Programs", "KiCad", "*", "bin", "kicad.exe"))
        if cands:
            return sorted(cands, key=_version_key)[-1]
        return shutil.which("kicad")
    if sys.platform == "darwin":
        for app in ("/Applications/KiCad/KiCad.app", "/Applications/KiCad.app",
                    os.path.expanduser("~/Applications/KiCad/KiCad.app")):
            exe = os.path.join(app, "Contents", "MacOS", "kicad")
            if os.path.isfile(exe):
                return exe
        return shutil.which("kicad")
    return shutil.which("kicad") or next(
        (p for p in ("/usr/bin/kicad", "/usr/local/bin/kicad") if os.path.isfile(p)), None
    )


def _version_key(path: str):
    ver = os.path.basename(os.path.dirname(os.path.dirname(path)))
    return [int(x) if x.isdigit() else 0 for x in ver.split(".")]


def open_project(project_file: str, kicad=None) -> bool:
    """Start KiCad with the project, detached from this plugin process."""
    exe = find_kicad(kicad)
    try:
        if exe is None:
            if sys.platform == "darwin":
                subprocess.Popen(["open", "-a", "KiCad", project_file])
                return True
            return False
        kwargs = {"stdin": subprocess.DEVNULL, "stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
        if sys.platform.startswith("win"):
            kwargs["creationflags"] = 0x00000008 | 0x00000200  # DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        else:
            kwargs["start_new_session"] = True
        subprocess.Popen([exe, project_file], cwd=os.path.dirname(project_file), **kwargs)
        return True
    except OSError:
        return False
