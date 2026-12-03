#!/usr/bin/env fish
# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
#
# Build ElageR (frontend + release binary), package it into dist/
# (tar.gz and .deb) and install it to /usr/bin/elager.
# Same behaviour as deploy.sh. fish has no `set -e`: every step is
# checked explicitly and aborts via `die`. Note: $version is a read-only
# fish variable (the fish version), hence $ver.

function usage
    echo 'Aufruf: fish deploy.fish [OPTION]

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
  dist/elager-<version>-linux-x86_64.tar.gz   Programm, README, LICENSE, Changelog, man/
  dist/elager_<version>_amd64.deb             /usr/bin/elager (nur mit dpkg-deb)
  dist/SHA256SUMS'
end

set -g work ''

function cleanup
    test -n "$work"; and rm -rf $work
end

function die
    echo "Fehler: $argv" >&2
    cleanup
    exit 1
end

function step
    printf '\n==> %s\n' "$argv"
end

# Man pages: source in man/ -> path below /usr/share/man (gzipped).
set -g man_pages \
    man/elager.1:man1/elager.1.gz \
    man/elager.ini.5:man5/elager.ini.5.gz \
    man/de/elager.1:de/man1/elager.1.gz \
    man/de/elager.ini.5:de/man5/elager.ini.5.gz \
    man/fr/elager.1:fr/man1/elager.1.gz \
    man/fr/elager.ini.5:fr/man5/elager.ini.5.gz \
    man/es/elager.1:es/man1/elager.1.gz \
    man/es/elager.ini.5:es/man5/elager.ini.5.gz \
    man/pt/elager.1:pt/man1/elager.1.gz \
    man/pt/elager.ini.5:pt/man5/elager.ini.5.gz

# Write the gzipped man pages that exist below $argv[1]; prints their relative paths.
function gzip_man
    for entry in $man_pages
        set -l parts (string split -m1 : $entry)
        set -l src $parts[1]
        set -l dst $parts[2]
        if test -f $src
            install -d -m755 $argv[1]/(path dirname $dst); or return 1
            gzip -9n -c $src >$argv[1]/$dst; or return 1
            chmod 644 $argv[1]/$dst
            echo $dst
        else
            echo "Hinweis: $src fehlt – Handbuchseite übersprungen." >&2
        end
    end
end

set -l build 1
set -l do_install 1
set -l use_deb 0
for arg in $argv
    switch $arg
        case --no-install
            set do_install 0
        case --install-only
            set build 0
        case --deb
            set use_deb 1
        case -h --help
            usage
            exit 0
        case '*'
            usage >&2
            die "unbekannte Option: $arg"
    end
end
if test $build -eq 0 -a $do_install -eq 0
    die "--no-install und --install-only schließen sich aus"
end
# Building as root (sudo ./deploy.fish) uses root's Rust toolchain and leaves
# root-owned files in frontend/ and target/; sudo is only needed for installing.
if test $build -eq 1 -a (id -u) -eq 0
    die "nicht mit sudo bzw. als root starten: gebaut wird als normaler Benutzer, sudo fragt das Skript nur zum Installieren selbst ab (nur --install-only darf als root laufen)"
end

# Always work from the repository root (directory of this script).
set -l root (path resolve (path dirname (status filename)))
cd $root; or die "Verzeichnis $root nicht erreichbar"

# Version from the [package] section of Cargo.toml.
set -l ver (awk -F'"' '/^\[/{p=($0=="[package]")} p && /^version *=/{print $2; exit}' Cargo.toml)
test -n "$ver"; or die "Version in Cargo.toml nicht gefunden"

set -l bin target/release/elager
set -l dist dist
set -l tarname elager-$ver-linux-x86_64
set -l debfile $dist/elager_$ver"_amd64.deb"

set -g work (mktemp -d (set -q TMPDIR; and echo $TMPDIR; or echo /tmp)/elager-deploy.XXXXXX)
or die "mktemp fehlgeschlagen"
umask 022

if test $build -eq 1
    step "Oberfläche bauen (frontend/dist)"
    command -q npm; or die "npm nicht gefunden"
    pushd frontend
    if test -f package-lock.json
        npm ci; or die "npm ci fehlgeschlagen"
    else
        npm install; or die "npm install fehlgeschlagen"
    end
    npm run build; or die "npm run build fehlgeschlagen"
    popd

    step "Programm bauen (cargo build --release)"
    command -q cargo; or die "cargo nicht gefunden"
    cargo build --release; or die "cargo build fehlgeschlagen"
    test -x $bin; or die "$bin wurde nicht erzeugt"

    step "Pakete erzeugen ($dist/)"
    mkdir -p $dist; or die "$dist/ kann nicht angelegt werden"

    # tar.gz: binary + documentation in a versioned top-level directory.
    mkdir $work/$tarname
    and install -m755 $bin $work/$tarname/elager
    and install -m644 README.md LICENSE Changelog.md $work/$tarname/
    or die "tar.gz-Inhalt kann nicht zusammengestellt werden"
    if test -d man
        cp -r man $work/$tarname/man; or die "man/ kann nicht kopiert werden"
    else
        echo "Hinweis: Ordner man/ fehlt – keine Handbuchseiten im tar.gz."
    end
    tar -C $work --owner=0 --group=0 --numeric-owner -czf $dist/$tarname.tar.gz $tarname
    or die "tar fehlgeschlagen"
    echo "  $dist/$tarname.tar.gz"

    # .deb: built with plain dpkg-deb, no further tools.
    if command -q dpkg-deb
        set -l pkg $work/deb
        install -d -m755 $pkg/DEBIAN $pkg/usr/bin $pkg/usr/share/doc/elager $pkg/usr/share/man
        and install -m755 $bin $pkg/usr/bin/elager
        or die "Paketinhalt kann nicht zusammengestellt werden"
        begin
            echo "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"
            echo "Upstream-Name: ElageR"
            echo "Source: https://github.com/Beerlesklopfer/ElageR"
            echo
            echo "Files: *"
            echo "Copyright: 2026 ElageR contributors"
            echo "License: AGPL-3.0-only"
            # Debian has no AGPL text in /usr/share/common-licenses: include it.
            sed -e 's/^[[:space:]]*$/./' -e 's/^/ /' LICENSE
        end >$pkg/usr/share/doc/elager/copyright
        chmod 644 $pkg/usr/share/doc/elager/copyright
        gzip_man $pkg/usr/share/man >/dev/null; or die "Handbuchseiten können nicht gepackt werden"
        rmdir $pkg/usr/share/man 2>/dev/null

        # Minimum glibc version the binary needs (highest GLIBC_x.y symbol).
        set -l glibc (grep -aoE 'GLIBC_[0-9]+(\.[0-9]+)+' $bin | sed 's/GLIBC_//' | sort -uV | tail -n1)
        set -l depends libc6
        test -n "$glibc"; and set depends "libc6 (>= $glibc)"
        set -l size (du -sk $pkg/usr | cut -f1)
        printf '%s\n' \
            "Package: elager" \
            "Version: $ver" \
            "Architecture: amd64" \
            "Maintainer: ElageR contributors" \
            "Installed-Size: $size" \
            "Depends: $depends" \
            "Section: misc" \
            "Priority: optional" \
            "Homepage: https://github.com/Beerlesklopfer/ElageR" \
            "Description: Elektronik-Lagerverwaltung, drop-in kompatibel zu EleLa" \
            " ElageR arbeitet direkt auf einer bestehenden EleLa-Datenbank (SQLite," \
            " PostgreSQL, MySQL/MariaDB) und bietet eine Web-Oberfläche sowie eine" \
            " KI-Schnittstelle (MCP)." >$pkg/DEBIAN/control
        chmod 644 $pkg/DEBIAN/control
        dpkg-deb --build --root-owner-group $pkg $debfile >/dev/null; or die "dpkg-deb fehlgeschlagen"
        echo "  $debfile"
    else
        echo "Hinweis: dpkg-deb nicht gefunden – das Debian-Paket wird übersprungen."
        rm -f $debfile
    end

    pushd $dist
    set -l files $tarname.tar.gz
    test -f (path basename $debfile); and set -a files (path basename $debfile)
    sha256sum $files >SHA256SUMS; or die "sha256sum fehlgeschlagen"
    popd
    ls -lh $dist
end

if test $do_install -eq 1
    if test $use_deb -eq 1
        command -q dpkg; or die "dpkg nicht gefunden – ohne --deb installieren"
        test -f $debfile; or die "$debfile fehlt – erst ohne --install-only bauen"
        step "Installieren: sudo dpkg -i $debfile"
        sudo dpkg -i $debfile; or die "dpkg -i fehlgeschlagen"
    else
        test -x $bin; or die "$bin fehlt – erst ohne --install-only bauen"
        step "Installieren: sudo install -m755 $bin /usr/bin/elager"
        sudo install -m755 $bin /usr/bin/elager; or die "Installation fehlgeschlagen"

        set -l pages (gzip_man $work/man)
        if test (count $pages) -gt 0
            step "Handbuchseiten installieren (/usr/share/man)"
            for page in $pages
                sudo install -Dm644 $work/man/$page /usr/share/man/$page
                or die "Handbuchseite $page kann nicht installiert werden"
            end
            command -q mandb; and sudo mandb -q
        end
    end

    step Installiert
    /usr/bin/elager --version
    set -l state_home $HOME/.local/state
    set -q XDG_STATE_HOME; and test -n "$XDG_STATE_HOME"; and set state_home $XDG_STATE_HOME
    echo "
Hinweis: Eine bereits laufende ElageR-Instanz im Hintergrund arbeitet noch mit
dem alten Programm und muss neu gestartet werden. Finden:
  ss -ltnp | grep elager
  cat $state_home/elager/elager.pid
Neu starten: kill <PID>, danach elager (bzw. elager --ini … serve) erneut aufrufen.

Der in Claude Code eingetragene MCP-Server verwendet /usr/bin/elager; er nutzt
die neue Fassung ab der nächsten Claude-Code-Sitzung (bzw. nach /mcp → reconnect)."
end

cleanup
