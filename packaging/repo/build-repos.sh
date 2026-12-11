#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
#
# Build the signed package repositories for the project website:
#   <out>/apt/   Debian/Ubuntu (dists/stable/main/binary-amd64, pool/main/e/elager)
#   <out>/rpm/   Fedora/RHEL/openSUSE (repodata/, signed packages)
#   <out>/elager.asc, <out>/elager.gpg   public signing key (armored, binary)
#   <out>/apt/elager.sources, <out>/rpm/elager.repo   ready-made source entries
# Packages: the .deb/.rpm assets of all published (not draft, not pre-)
# releases of the GitHub repository, fetched with gh.
#
# Environment:
#   ELAGER_REPO_GPG_PRIVATE_KEY  armored private signing key (required)
#   ELAGER_REPO_GPG_PASSPHRASE   its passphrase (empty: key without one)
#   ELAGER_REPO_URL              public base URL, e.g. https://elager.bernau.family
#   GH_REPO, GH_TOKEN            repository and token for gh
# Needs gh, gpg, apt-ftparchive (apt-utils), createrepo_c and rpmsign (rpm).
# Without a key the script stops: repositories are never published unsigned.

set -euo pipefail

die() { echo "Fehler: $*" >&2; exit 1; }

[[ $# -eq 1 ]] || die "Aufruf: $0 <Zielordner>"
out=$1
url=${ELAGER_REPO_URL:?ELAGER_REPO_URL fehlt}
url=${url%/}
[[ -n ${ELAGER_REPO_GPG_PRIVATE_KEY:-} ]] || die "ELAGER_REPO_GPG_PRIVATE_KEY fehlt – Paketquellen werden nicht unsigniert veröffentlicht"
for tool in gh gpg apt-ftparchive createrepo_c rpmsign; do
    command -v "$tool" >/dev/null || die "$tool nicht gefunden"
done

work=$(mktemp -d "${TMPDIR:-/tmp}/elager-repo.XXXXXX")
trap 'gpgconf --homedir "$work/gnupg" --kill all >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
umask 022

# --- signing key in a throwaway keyring --------------------------------------
export GNUPGHOME="$work/gnupg"
install -d -m700 "$GNUPGHOME"
pass="$work/passphrase"
printf '%s' "${ELAGER_REPO_GPG_PASSPHRASE:-}" >"$pass"
chmod 600 "$pass"
printf '%s\n' "$ELAGER_REPO_GPG_PRIVATE_KEY" | gpg --batch --quiet --import
keyid=$(gpg --batch --with-colons --list-secret-keys | awk -F: '$1=="fpr"{print $10; exit}')
[[ -n $keyid ]] || die "kein privater Schlüssel in ELAGER_REPO_GPG_PRIVATE_KEY"
echo "Signaturschlüssel: $keyid"
gpg_sign=(gpg --batch --yes --pinentry-mode loopback --passphrase-file "$pass" --local-user "$keyid")

mkdir -p "$out"
gpg --batch --armor --export "$keyid" >"$out/elager.asc"
gpg --batch --export "$keyid" >"$out/elager.gpg"

# --- packages of the published releases --------------------------------------
dl="$work/download"
mkdir -p "$dl"
mapfile -t tags < <(gh release list --limit 200 --json tagName,isDraft,isPrerelease \
    --jq '.[] | select((.isDraft | not) and (.isPrerelease | not)) | .tagName')
for tag in "${tags[@]}"; do
    gh release download "$tag" --dir "$dl" --pattern '*.deb' --pattern '*.rpm' --skip-existing \
        || echo "Hinweis: $tag hat keine .deb/.rpm-Pakete"
done
shopt -s nullglob
debs=("$dl"/*.deb)
rpms=("$dl"/*.rpm)
echo "Pakete: ${#debs[@]} deb, ${#rpms[@]} rpm"

# --- apt ----------------------------------------------------------------------
apt="$out/apt"
pool="$apt/pool/main/e/elager"
bindir="$apt/dists/stable/main/binary-amd64"
mkdir -p "$pool" "$bindir"
[[ ${#debs[@]} -eq 0 ]] || cp "${debs[@]}" "$pool/"
(
    cd "$apt"
    apt-ftparchive packages pool >dists/stable/main/binary-amd64/Packages
    gzip -9nkf dists/stable/main/binary-amd64/Packages
    apt-ftparchive \
        -o APT::FTPArchive::Release::Origin=ElageR \
        -o APT::FTPArchive::Release::Label=ElageR \
        -o APT::FTPArchive::Release::Suite=stable \
        -o APT::FTPArchive::Release::Codename=stable \
        -o APT::FTPArchive::Release::Architectures=amd64 \
        -o APT::FTPArchive::Release::Components=main \
        -o APT::FTPArchive::Release::Description="ElageR-Pakete" \
        release dists/stable >"$work/Release"
    mv "$work/Release" dists/stable/Release
    "${gpg_sign[@]}" --clearsign -o dists/stable/InRelease dists/stable/Release
    "${gpg_sign[@]}" --armor --detach-sign -o dists/stable/Release.gpg dists/stable/Release
)
cat >"$apt/elager.sources" <<EOF
Types: deb
URIs: $url/apt
Suites: stable
Components: main
Architectures: amd64
Signed-By: /etc/apt/keyrings/elager.gpg
EOF

# --- rpm ----------------------------------------------------------------------
rpmdir="$out/rpm"
mkdir -p "$rpmdir/packages"
if [[ ${#rpms[@]} -gt 0 ]]; then
    cp "${rpms[@]}" "$rpmdir/packages/"
    # sign the packages themselves (the release assets stay unsigned)
    rpmsign --addsign \
        --define "_gpg_name $keyid" \
        --define "_gpg_sign_cmd_extra_args --pinentry-mode loopback --passphrase-file $pass" \
        "$rpmdir"/packages/*.rpm >/dev/null
fi
createrepo_c --quiet "$rpmdir"
"${gpg_sign[@]}" --armor --detach-sign -o "$rpmdir/repodata/repomd.xml.asc" "$rpmdir/repodata/repomd.xml"
cat >"$rpmdir/elager.repo" <<EOF
[elager]
name=ElageR
baseurl=$url/rpm
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=$url/elager.asc
EOF

echo "Paketquellen in $out: apt/, rpm/, elager.asc, elager.gpg"
