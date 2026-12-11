#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Write the plugin's SVG icons (own simple drawings) and render them to PNG with Inkscape.

The PNGs are committed; run this only after changing a drawing:
    python3 art/make_icons.py
"""

import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)

THEMES = {
    "light": {"ink": "#3a3f44", "accent": "#1f6fb2"},
    "dark": {"ink": "#d8dde2", "accent": "#6cb6ff"},
}

TRAY = '<path d="M4 14v5h16v-5" fill="none" stroke="{ink}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>'

DRAWINGS = {
    # arrow down into the tray: fetch from ElageR
    "pull": TRAY + '<path d="M12 3v10M7.5 8.5 12 13l4.5-4.5" fill="none" stroke="{accent}" stroke-width="2.2" '
    'stroke-linecap="round" stroke-linejoin="round"/>',
    # arrow up out of the tray: save to ElageR
    "push": TRAY + '<path d="M12 13V3M7.5 7.5 12 3l4.5 4.5" fill="none" stroke="{accent}" stroke-width="2.2" '
    'stroke-linecap="round" stroke-linejoin="round"/>',
    # two turning arrows: update from the server
    "update": '<path d="M18.5 9A7 7 0 0 0 6 7.2M5.5 15A7 7 0 0 0 18 16.8" fill="none" stroke="{accent}" '
    'stroke-width="2.2" stroke-linecap="round"/>'
    '<path d="M6 3.5v4h4M18 20.5v-4h-4" fill="none" stroke="{ink}" stroke-width="2" stroke-linecap="round" '
    'stroke-linejoin="round"/>',
    # three sliders: settings
    "settings": '<path d="M4 6h16M4 12h16M4 18h16" stroke="{ink}" stroke-width="2" stroke-linecap="round"/>'
    '<circle cx="9" cy="6" r="2.4" fill="{accent}"/><circle cx="15" cy="12" r="2.4" fill="{accent}"/>'
    '<circle cx="7" cy="18" r="2.4" fill="{accent}"/>',
}

# package icon for the Plugin and Content Manager (64×64): a board outline with up/down arrows
PACKAGE = (
    '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64">'
    '<rect x="4" y="4" width="56" height="56" rx="10" fill="#1f6fb2"/>'
    '<rect x="13" y="15" width="38" height="34" rx="3" fill="none" stroke="#ffffff" stroke-width="3"/>'
    '<path d="M25 22v20M19 36l6 6 6-6M39 42V22M33 28l6-6 6 6" fill="none" stroke="#ffffff" stroke-width="3.2" '
    'stroke-linecap="round" stroke-linejoin="round"/>'
    "</svg>"
)


def svg(body: str, colors: dict) -> str:
    return ('<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">'
            + body.format(**colors) + "</svg>")


def render(src: str, dst: str, size: int) -> None:
    subprocess.run(["inkscape", src, "--export-type=png", f"--export-filename={dst}",
                    f"--export-width={size}", f"--export-height={size}"], check=True, capture_output=True)


def main() -> int:
    if not shutil.which("inkscape"):
        print("inkscape fehlt", file=sys.stderr)
        return 1
    icons = os.path.join(ROOT, "plugins", "icons")
    os.makedirs(icons, exist_ok=True)
    for name, body in DRAWINGS.items():
        for theme, colors in THEMES.items():
            src = os.path.join(HERE, f"{name}-{theme}.svg")
            with open(src, "w", encoding="utf-8") as f:
                f.write(svg(body, colors) + "\n")
            render(src, os.path.join(icons, f"{name}-{theme}.png"), 24)
            render(src, os.path.join(icons, f"{name}-{theme}@2x.png"), 48)
    src = os.path.join(HERE, "package-icon.svg")
    with open(src, "w", encoding="utf-8") as f:
        f.write(PACKAGE + "\n")
    os.makedirs(os.path.join(ROOT, "resources"), exist_ok=True)
    render(src, os.path.join(ROOT, "resources", "icon.png"), 64)
    return 0


if __name__ == "__main__":
    sys.exit(main())
