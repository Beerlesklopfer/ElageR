# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""KiCad IPC plugin action: Vom Server aktualisieren."""

import os
import sys

# KiCad starts this file with the plugin's venv Python; the package lies next to it
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from elager_sync.app import run  # noqa: E402

if __name__ == "__main__":
    sys.exit(run("update"))
