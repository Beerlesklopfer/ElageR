#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
#
# Build ElageR (frontend + release binary), package it into dist/
# (tar.gz and .deb) and install it to /usr/bin/elager.
# Same behaviour as deploy.fish.

set -euo pipefail

usage() {
    cat <<'EOF'
Aufruf: ./deploy.sh [OPTION]

Baut die Oberfläche (frontend/dist) und das Programm (cargo build --release),
legt Pakete in dist/ ab und installiert nach /usr/bin/elager (fragt nach dem
sudo-Passwort).

  --no-install    nur bauen und Pakete erzeugen, nicht installieren
  --install-only  nicht bauen, vorhandenes target/release/elager installieren
                  (mit --deb: vorhandenes Paket aus dist/)
  --deb           über das Debian-Paket installieren (sudo dpkg -i) statt
                  sudo install
  -h, --help      diese Hilfe

Pakete:
  dist/elager-<version>-linux-x86_64.tar.gz   Programm, README, LICENSE, Changelog
  dist/elager_<version>_amd64.deb             /usr/bin/elager (nur mit dpkg-deb)
  dist/SHA256SUMS
EOF
}

die() { echo "Fehler: $*" >&2; exit 1; }
step() { printf '\n==> %s\n' "$*"; }

build=1
install=1
use_deb=0
for arg in "$@"; do
    case "$arg" in
        --no-install) install=0 ;;
        --install-only) build=0 ;;
        --deb) use_deb=1 ;;
        -h|--help) usage; exit 0 ;;
        *) usage >&2; die "unbekannte Option: $arg" ;;
    esac
done
if [[ $build -eq 0 && $install -eq 0 ]]; then
    die "--no-install und --install-only schließen sich aus"
fi
# Building as root (sudo ./deploy.sh) uses root's Rust toolchain and leaves
# root-owned files in frontend/ and target/; sudo is only needed for installing.
if [[ $build -eq 1 && $EUID -eq 0 ]]; then
    die "nicht mit sudo bzw. als root starten: gebaut wird als normaler Benutzer, sudo fragt das Skript nur zum Installieren selbst ab (nur --install-only darf als root laufen)"
fi

# Always work from the repository root (directory of this script).
root=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
cd "$root"

# Version from the [package] section of Cargo.toml.
version=$(awk -F'"' '/^\[/{p=($0=="[package]")} p && /^version *=/{print $2; exit}' Cargo.toml)
[[ -n $version ]] || die "Version in Cargo.toml nicht gefunden"

bin=target/release/elager
dist=dist
tarname="elager-$version-linux-x86_64"
debfile="$dist/elager_${version}_amd64.deb"

# Man pages: source in man/ -> path below /usr/share/man (gzipped).
man_pages=(
    "man/elager.1:man1/elager.1.gz"
    "man/elager.ini.5:man5/elager.ini.5.gz"
    "man/de/elager.1:de/man1/elager.1.gz"
    "man/de/elager.ini.5:de/man5/elager.ini.5.gz"
    "man/fr/elager.1:fr/man1/elager.1.gz"
    "man/fr/elager.ini.5:fr/man5/elager.ini.5.gz"
    "man/es/elager.1:es/man1/elager.1.gz"
    "man/es/elager.ini.5:es/man5/elager.ini.5.gz"
    "man/pt/elager.1:pt/man1/elager.1.gz"
    "man/pt/elager.ini.5:pt/man5/elager.ini.5.gz"
)

work=$(mktemp -d "${TMPDIR:-/tmp}/elager-deploy.XXXXXX")
trap 'rm -rf "$work"' EXIT
umask 022

# Write the gzipped man pages that exist below $1; prints their relative paths.
gzip_man() {
    local entry src dst
    for entry in "${man_pages[@]}"; do
        src=${entry%%:*}
        dst=${entry#*:}
        if [[ -f $src ]]; then
            install -d -m755 "$1/${dst%/*}"
            gzip -9n -c "$src" >"$1/$dst"
            chmod 644 "$1/$dst"
            echo "$dst"
        else
            echo "Hinweis: $src fehlt – Handbuchseite übersprungen." >&2
        fi
    done
}

if [[ $build -eq 1 ]]; then
    step "Oberfläche bauen (frontend/dist)"
    command -v npm >/dev/null || die "npm nicht gefunden"
    (
        cd frontend
        if [[ -f package-lock.json ]]; then npm ci; else npm install; fi
        npm run build
    )

    step "Programm bauen (cargo build --release)"
    command -v cargo >/dev/null || die "cargo nicht gefunden"
    cargo build --release
    [[ -x $bin ]] || die "$bin wurde nicht erzeugt"

    step "Pakete erzeugen ($dist/)"
    mkdir -p "$dist"

    # tar.gz: binary + documentation in a versioned top-level directory.
    mkdir "$work/$tarname"
    install -m755 "$bin" "$work/$tarname/elager"
    install -m644 README.md LICENSE Changelog.md "$work/$tarname/"
    if [[ -d man ]]; then
        cp -r man "$work/$tarname/man"
    else
        echo "Hinweis: Ordner man/ fehlt – keine Handbuchseiten im tar.gz."
    fi
    tar -C "$work" --owner=0 --group=0 --numeric-owner -czf "$dist/$tarname.tar.gz" "$tarname"
    echo "  $dist/$tarname.tar.gz"

    # .deb: built with plain dpkg-deb, no further tools.
    if command -v dpkg-deb >/dev/null; then
        pkg="$work/deb"
        install -d -m755 "$pkg/DEBIAN" "$pkg/usr/bin" "$pkg/usr/share/doc/elager"
        install -m755 "$bin" "$pkg/usr/bin/elager"
        {
            echo "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"
            echo "Upstream-Name: ElageR"
            echo "Source: https://github.com/Beerlesklopfer/ElageR"
            echo
            echo "Files: *"
            echo "Copyright: 2026 ElageR contributors"
            echo "License: AGPL-3.0-only"
            # Debian has no AGPL text in /usr/share/common-licenses: include it.
            sed -e 's/^[[:space:]]*$/./' -e 's/^/ /' LICENSE
        } >"$pkg/usr/share/doc/elager/copyright"
        chmod 644 "$pkg/usr/share/doc/elager/copyright"
        install -d -m755 "$pkg/usr/share/man"
        gzip_man "$pkg/usr/share/man" >/dev/null
        rmdir "$pkg/usr/share/man" 2>/dev/null || true

        # Minimum glibc version the binary needs (highest GLIBC_x.y symbol).
        glibc=$(grep -aoE 'GLIBC_[0-9]+(\.[0-9]+)+' "$bin" | sed 's/GLIBC_//' | sort -uV | tail -n1 || true)
        depends="libc6${glibc:+ (>= $glibc)}"
        size=$(du -sk "$pkg/usr" | cut -f1)
        cat >"$pkg/DEBIAN/control" <<EOF
Package: elager
Version: $version
Architecture: amd64
Maintainer: ElageR contributors
Installed-Size: $size
Depends: $depends
Section: misc
Priority: optional
Homepage: https://github.com/Beerlesklopfer/ElageR
Description: Elektronik-Lagerverwaltung, drop-in kompatibel zu EleLa
 ElageR arbeitet direkt auf einer bestehenden EleLa-Datenbank (SQLite,
 PostgreSQL, MySQL/MariaDB) und bietet eine Web-Oberfläche sowie eine
 KI-Schnittstelle (MCP).
EOF
        chmod 644 "$pkg/DEBIAN/control"
        dpkg-deb --build --root-owner-group "$pkg" "$debfile" >/dev/null
        echo "  $debfile"
    else
        echo "Hinweis: dpkg-deb nicht gefunden – das Debian-Paket wird übersprungen."
        rm -f "$debfile"
    fi

    (
        cd "$dist"
        files=("$tarname.tar.gz")
        [[ -f ${debfile##*/} ]] && files+=("${debfile##*/}")
        sha256sum "${files[@]}" >SHA256SUMS
    )
    ls -lh "$dist"
fi

if [[ $install -eq 1 ]]; then
    if [[ $use_deb -eq 1 ]]; then
        command -v dpkg >/dev/null || die "dpkg nicht gefunden – ohne --deb installieren"
        [[ -f $debfile ]] || die "$debfile fehlt – erst ohne --install-only bauen"
        step "Installieren: sudo dpkg -i $debfile"
        sudo dpkg -i "$debfile"
    else
        [[ -x $bin ]] || die "$bin fehlt – erst ohne --install-only bauen"
        step "Installieren: sudo install -m755 $bin /usr/bin/elager"
        sudo install -m755 "$bin" /usr/bin/elager

        mapfile -t pages < <(gzip_man "$work/man")
        if [[ ${#pages[@]} -gt 0 ]]; then
            step "Handbuchseiten installieren (/usr/share/man)"
            for page in "${pages[@]}"; do
                sudo install -Dm644 "$work/man/$page" "/usr/share/man/$page"
            done
            if command -v mandb >/dev/null; then sudo mandb -q || true; fi
        fi
    fi

    step "Installiert"
    /usr/bin/elager --version
    pidfile="${XDG_STATE_HOME:-$HOME/.local/state}/elager/elager.pid"
    cat <<EOF

Hinweis: Eine bereits laufende ElageR-Instanz im Hintergrund arbeitet noch mit
dem alten Programm und muss neu gestartet werden. Finden:
  ss -ltnp | grep elager
  cat $pidfile
Neu starten: kill <PID>, danach elager (bzw. elager --ini … serve) erneut aufrufen.

Der in Claude Code eingetragene MCP-Server verwendet /usr/bin/elager; er nutzt
die neue Fassung ab der nächsten Claude-Code-Sitzung (bzw. nach /mcp → reconnect).
EOF
fi
