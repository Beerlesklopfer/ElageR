# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""`python -m elager_sync pull|push|update|settings [--console]` – the actions without KiCad."""

import sys

from .app import main

sys.exit(main())
