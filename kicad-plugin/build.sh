#!/bin/sh
# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
#
# Build the PCM package dist/elager-kicad-plugin-<version>.zip, installable in
# KiCad 9.0.1+ via "Plugin and Content Manager → Install from File…".
# The version comes from plugins/elager_sync/__init__.py (__version__).
#
# Layout of the archive (KiCad PCM, plugin with IPC runtime):
#   metadata.json          package description, versions[].runtime = "ipc"
#   plugins/plugin.json    IPC plugin: actions, entrypoints, icons
#   plugins/requirements.txt, plugins/*.py, plugins/elager_sync/, plugins/icons/
#   resources/icon.png     64×64 icon shown in the PCM
set -eu
cd "$(dirname "$0")"

python3 - <<'EOF'
import json, os, re, sys, zipfile

src = open("plugins/elager_sync/__init__.py", encoding="utf-8").read()
version = re.search(r'^__version__ = "([^"]+)"', src, re.M).group(1)
ident = re.search(r'^PLUGIN_ID = "([^"]+)"', src, re.M).group(1)

meta = json.loads(open("metadata.template.json", encoding="utf-8").read().replace("@VERSION@", version))
plugin = json.load(open("plugins/plugin.json", encoding="utf-8"))

# consistency checks (the identifiers must match, every referenced file must exist)
errors = []
if meta["identifier"] != ident or plugin["identifier"] != ident:
    errors.append(f"identifier: metadata {meta['identifier']}, plugin.json {plugin['identifier']}, __init__ {ident}")
if not re.fullmatch(r"\d{1,4}(\.\d{1,4}(\.\d{1,6})?)?", version):
    errors.append(f"version {version} does not match the PCM pattern")
for a in plugin["actions"]:
    for f in [a["entrypoint"], *a.get("icons-light", []), *a.get("icons-dark", [])]:
        if not os.path.isfile(os.path.join("plugins", f)):
            errors.append(f"missing plugins/{f}")
for f in ("plugins/requirements.txt", "resources/icon.png"):
    if not os.path.isfile(f):
        errors.append(f"missing {f}")
if errors:
    sys.exit("build.sh: " + "; ".join(errors))

os.makedirs("dist", exist_ok=True)
out = f"dist/elager-kicad-plugin-{version}.zip"
files = []
for root, dirs, names in os.walk("plugins"):
    dirs[:] = sorted(d for d in dirs if d != "__pycache__" and not d.startswith("."))
    for n in sorted(names):
        if n.endswith((".pyc", ".pyo")) or n.startswith("."):
            continue
        files.append(os.path.join(root, n))
files.append("resources/icon.png")

install_size = sum(os.path.getsize(f) for f in files)
meta["versions"][0]["install_size"] = install_size

def add(z, arcname, data):
    # fixed timestamp: the same sources give the same archive
    info = zipfile.ZipInfo(arcname, date_time=(2026, 1, 1, 0, 0, 0))
    info.compress_type = zipfile.ZIP_DEFLATED
    info.external_attr = 0o644 << 16
    z.writestr(info, data)

with zipfile.ZipFile(out, "w") as z:
    add(z, "metadata.json", json.dumps(meta, indent=2, ensure_ascii=False) + "\n")
    for f in files:
        with open(f, "rb") as fh:
            add(z, f.replace(os.sep, "/"), fh.read())
print(f"{out} ({version}, {len(files)} Dateien, {os.path.getsize(out)} Bytes)")
EOF
