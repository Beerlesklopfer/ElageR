# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Sync logic: skip rules, manifest, plans (pure functions) and their execution.

Relative paths ("rel") always use "/" as separator, on every OS. Files are
copied byte for byte; nothing here parses or edits KiCad files.
"""

from __future__ import annotations

import datetime as _dt
import fnmatch
import hashlib
import json
import os
import re
import sys
import time
import unicodedata
from dataclasses import dataclass, field
from typing import Callable, Dict, List, Optional, Set, Tuple

from .davclient import DavClient, DavError, Entry

MANIFEST = ".elager-sync.json"
MANIFEST_FORMAT = 1

# statuses of a single file that are reported, not fatal: forbidden, gone, too large
REFUSED = (403, 404, 413)

# conflict copies made by this plugin: never uploaded
CONFLICT_RE = re.compile(r"\.server-\d{8}-\d{6}(\.|$)")

# settings and database files: ElageR hides and refuses them over WebDAV
# (src/files.rs sensitive_name); private keys are never synced either
SENSITIVE_SUFFIXES = (".ini", ".ini.bak", ".sq3", ".sqlite", ".sqlite3", ".db", ".env", ".pem", ".key")

# names Windows cannot store (checked on every OS, so a pull never fails midway there)
WIN_RESERVED = {"con", "prn", "aux", "nul"} | {f"com{i}" for i in range(1, 10)} | {f"lpt{i}" for i in range(1, 10)}
WIN_BAD_CHARS = set('<>:"|?*\\')


# ---------------------------------------------------------------- skip rules


def skip_reason(rel: str, is_dir: bool = False, sync_prl: bool = False) -> Optional[str]:
    """Why a path is not synced (None: it is). Checked for every segment."""
    parts = rel.split("/")
    for i, name in enumerate(parts):
        last = i == len(parts) - 1
        seg_is_dir = is_dir or not last
        if not name or name in (".", ".."):
            return "ungültiger Pfad"
        if name.startswith("."):
            return "versteckt"
        low = name.lower()
        if low.endswith(SENSITIVE_SUFFIXES) or ".elager-tmp" in low:
            return "Einstellungs-/Datenbankdatei (vom Server gesperrt)"
        if seg_is_dir and name.endswith("-backups"):
            return "Sicherungsordner"
        if name == "#auto_saved_files#":
            return "Autosave-Liste"
        if name.startswith("_autosave-"):
            return "Autosave"
        if not seg_is_dir:
            if fnmatch.fnmatchcase(name, "~*.lck"):
                return "Sperrdatei"
            if name == "fp-info-cache":
                return "Cache"
            if name.endswith(".kicad_prl") and not sync_prl:
                return "lokale Projekteinstellungen (.kicad_prl)"
            if CONFLICT_RE.search(name):
                return "Konfliktkopie"
            if name.endswith(".elager-tmp"):
                return "temporär"
    return None


def is_skipped(rel: str, is_dir: bool = False, sync_prl: bool = False) -> bool:
    return skip_reason(rel, is_dir, sync_prl) is not None


def safe_segment(seg: str) -> bool:
    """One file or folder name that every OS can store and that stays in its folder."""
    if seg in ("", ".", "..") or "/" in seg:
        return False
    if any(ord(c) < 32 for c in seg) or any(c in WIN_BAD_CHARS for c in seg):
        return False
    if seg[-1] in ". ":
        return False
    return seg.split(".")[0].strip().lower() not in WIN_RESERVED


def safe_rel(rel: str) -> bool:
    """A relative path that stays inside its folder and can be written on every OS."""
    if not rel or rel.startswith("/"):
        return False
    return all(safe_segment(seg) for seg in rel.split("/"))


# ---------------------------------------------------------------- report


@dataclass
class Report:
    downloaded: List[str] = field(default_factory=list)
    uploaded: List[str] = field(default_factory=list)
    deleted_remote: List[str] = field(default_factory=list)
    deleted_local: List[str] = field(default_factory=list)
    adopted: List[str] = field(default_factory=list)  # same content on both sides
    unchanged: int = 0
    skipped: List[Tuple[str, str]] = field(default_factory=list)  # (rel, reason)
    conflicts: List[Tuple[str, str, Optional[str]]] = field(default_factory=list)  # (rel, why, copy)
    refused: List[Tuple[str, str]] = field(default_factory=list)  # (rel, server message)
    notes: List[str] = field(default_factory=list)

    @property
    def ok(self) -> bool:
        return not self.conflicts and not self.refused

    def summary(self, title: str) -> str:
        lines = [title, ""]

        def block(label: str, items: List[str], limit: int = 15) -> None:
            lines.append(f"{label}: {len(items)}")
            for it in items[:limit]:
                lines.append(f"  • {it}")
            if len(items) > limit:
                lines.append(f"  … und {len(items) - limit} weitere")

        block("Heruntergeladen", self.downloaded)
        block("Hochgeladen", self.uploaded)
        if self.deleted_remote:
            block("Auf dem Server gelöscht", self.deleted_remote)
        if self.deleted_local:
            block("Lokal gelöscht", self.deleted_local)
        if self.adopted:
            block("Gleich auf beiden Seiten (übernommen)", self.adopted)
        lines.append(f"Unverändert: {self.unchanged}")
        lines.append(f"Übersprungen: {len(self.skipped)}")
        block(
            "Konflikte",
            [f"{r}: {why}" + (f" → Serverfassung: {c}" if c else "") for r, why, c in self.conflicts],
        )
        if self.refused:
            block("Vom Server abgelehnt", [f"{r}: {m}" for r, m in self.refused])
        if self.notes:
            lines.append("")
            lines.append("Hinweise:")
            lines.extend(f"  • {n}" for n in self.notes)
        return "\n".join(lines)


# ---------------------------------------------------------------- local side


def local_path(folder: str, rel: str) -> str:
    return os.path.join(folder, *rel.split("/"))


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def scan_local(folder: str, sync_prl: bool = False, report: Optional[Report] = None) -> Dict[str, str]:
    """All synced files below folder: {rel: sha256}."""
    out: Dict[str, str] = {}
    for dirpath, dirnames, filenames in os.walk(folder):
        reldir = os.path.relpath(dirpath, folder).replace(os.sep, "/")
        reldir = "" if reldir == "." else reldir + "/"
        keep = []
        for d in sorted(dirnames):
            why = skip_reason(reldir + d, True, sync_prl)
            if why is None:
                keep.append(d)
            elif report is not None and why != "versteckt":
                report.skipped.append((reldir + d + "/", why))
        dirnames[:] = keep
        for fn in sorted(filenames):
            rel = reldir + _nfc(fn)
            why = skip_reason(rel, False, sync_prl)
            if why is not None:
                if report is not None and fn != MANIFEST and why != "versteckt":
                    report.skipped.append((rel, why))
                continue
            p = os.path.join(dirpath, fn)
            if not os.path.isfile(p):
                continue
            out[rel] = sha256_file(p)
    return out


def write_atomic(path: str, data: bytes) -> None:
    """Write a file byte for byte via a hidden temporary file in the same folder."""
    d = os.path.dirname(path)
    os.makedirs(d, exist_ok=True)
    tmp = os.path.join(d, f".{os.path.basename(path)}.{os.getpid()}.elager-tmp")
    with open(tmp, "wb") as f:
        f.write(data)
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def conflict_name(rel: str, stamp: Optional[str] = None) -> str:
    """`dir/board.kicad_pcb` → `dir/board.server-20261211-142233.kicad_pcb`."""
    stamp = stamp or time.strftime("%Y%m%d-%H%M%S")
    head, _, name = rel.rpartition("/")
    stem, dot, ext = name.rpartition(".")
    if not dot or not stem:
        new = f"{name}.server-{stamp}"
    else:
        new = f"{stem}.server-{stamp}.{ext}"
    return f"{head}/{new}" if head else new


def original_of_copy(rel: str) -> Optional[str]:
    """`dir/b.server-20261211-142233.kicad_pcb` → `dir/b.kicad_pcb`; None if rel is no conflict copy."""
    head, _, name = rel.rpartition("/")
    new, n = re.subn(r"\.server-\d{8}-\d{6}(?=\.|$)", "", name, count=1)
    if not n or not new:
        return None
    return f"{head}/{new}" if head else new


def pending_conflicts(folder: str) -> Dict[str, str]:
    """Conflict copies still lying in folder: {original rel: copy rel}."""
    out: Dict[str, str] = {}
    for dirpath, dirnames, filenames in os.walk(folder):
        reldir = os.path.relpath(dirpath, folder).replace(os.sep, "/")
        reldir = "" if reldir == "." else reldir + "/"
        dirnames[:] = [d for d in dirnames if not is_skipped(reldir + d, True)]
        for fn in sorted(filenames):
            orig = original_of_copy(reldir + _nfc(fn))
            if orig is not None:
                out.setdefault(orig, reldir + fn)
    return out


def name_key(rel: str) -> str:
    """How a case-insensitive, normalising file system (Windows, macOS) sees a path."""
    return unicodedata.normalize("NFC", rel).casefold()


def _nfc(name: str) -> str:
    # macOS may hand out decomposed (NFD) names; the server and the manifest use NFC
    return unicodedata.normalize("NFC", name) if sys.platform == "darwin" else name


# ---------------------------------------------------------------- manifest


def load_manifest(folder: str) -> Optional[dict]:
    p = os.path.join(folder, MANIFEST)
    if not os.path.isfile(p):
        return None
    with open(p, "r", encoding="utf-8") as f:
        m = json.load(f)
    if not isinstance(m, dict) or not isinstance(m.get("files"), dict) or not m.get("remote_path"):
        raise ValueError(f"{MANIFEST} ist beschädigt")
    return m


def save_manifest(folder: str, manifest: dict) -> None:
    manifest["format"] = MANIFEST_FORMAT
    manifest["updated"] = _dt.datetime.now(_dt.timezone.utc).isoformat(timespec="seconds")
    data = json.dumps(manifest, indent=2, ensure_ascii=False, sort_keys=True).encode("utf-8")
    write_atomic(os.path.join(folder, MANIFEST), data + b"\n")


def new_manifest(client: DavClient, remote_path: str, user: str) -> dict:
    return {
        "format": MANIFEST_FORMAT,
        "server": client.url_of(""),
        "remote_path": remote_path.rstrip("/"),
        "remote_url": client.url_of(remote_path.rstrip("/") + "/"),
        "user": user,
        "files": {},
    }


def file_record(entry: Entry, sha: str) -> dict:
    return {"etag": entry.etag, "size": entry.size, "mtime": entry.mtime, "sha256": sha}


def _fetched(entry: Entry, data: bytes, etag: Optional[str]) -> Entry:
    """The listing entry, with the ETag the GET returned for exactly these bytes."""
    if not etag or etag == entry.etag:
        return entry
    return Entry(entry.path, False, etag, len(data), entry.mtime)


# ---------------------------------------------------------------- remote side


@dataclass
class RemoteTree:
    files: Dict[str, Entry]
    dirs: Set[str]
    # name keys (see name_key) of entries that collide on Windows/macOS: never synced
    blocked: Set[str] = field(default_factory=set)

    def is_blocked(self, rel: str) -> bool:
        parts = name_key(rel).split("/")
        return any("/".join(parts[:i]) in self.blocked for i in range(1, len(parts) + 1))


def scan_remote(
    client: DavClient, remote_dir: str, sync_prl: bool = False, report: Optional[Report] = None
) -> RemoteTree:
    """All synced files below remote_dir.

    Names that differ only in case or Unicode form (`Lib`/`lib`, NFC/NFD) would
    collapse into one file on Windows and macOS: all of them are skipped.
    """
    base = remote_dir.rstrip("/")
    tree = RemoteTree({}, set())
    todo = [""]
    while todo:
        reldir = todo.pop()
        prefix = reldir + "/" if reldir else ""
        listed = []
        for e in client.list_dir(base + ("/" + reldir if reldir else "")):
            if not e.path.startswith(base + "/" + prefix):
                continue
            rel = e.path[len(base) + 1:]
            name = rel[len(prefix):]
            if not safe_segment(name):
                if report is not None and not name.startswith("."):
                    report.skipped.append((rel, "Name ist lokal nicht speicherbar"))
                continue
            why = skip_reason(rel, e.is_dir, sync_prl)
            if why is not None:
                if report is not None and why != "versteckt":
                    report.skipped.append((rel + ("/" if e.is_dir else ""), why))
                continue
            listed.append((rel, e))
        groups: Dict[str, List[str]] = {}
        for rel, _ in listed:
            groups.setdefault(name_key(rel), []).append(rel)
        for key, rels in groups.items():
            if len(rels) > 1:
                tree.blocked.add(key)
                if report is not None:
                    report.notes.append("Auf dem Server unterscheiden sich nur in Groß-/Kleinschreibung oder "
                                        f"Unicode-Form: {', '.join(sorted(rels))} – übersprungen, bitte auf dem "
                                        "Server umbenennen")
                    for r in rels:
                        report.skipped.append((r, "Namenskonflikt (Groß-/Kleinschreibung)"))
        for rel, e in listed:
            if name_key(rel) in tree.blocked:
                continue
            if e.is_dir:
                tree.dirs.add(rel)
                todo.append(rel)
            else:
                tree.files[rel] = e
    return tree


# ---------------------------------------------------------------- plans (pure)


@dataclass
class PushPlan:
    upload_changed: List[Tuple[str, Optional[str]]] = field(default_factory=list)  # (rel, If-Match)
    upload_new: List[str] = field(default_factory=list)  # If-None-Match: *
    conflicts: List[Tuple[str, str]] = field(default_factory=list)  # (rel, why): keep local, fetch server copy
    both_new: List[str] = field(default_factory=list)  # compare content first
    delete_candidates: List[Tuple[str, Optional[str]]] = field(default_factory=list)  # (rel, etag)
    forget: List[str] = field(default_factory=list)  # gone on both sides
    notes: List[str] = field(default_factory=list)
    unchanged: int = 0


def plan_push(local: Dict[str, str], known: Dict[str, dict], remote: Dict[str, Entry]) -> PushPlan:
    """Decide per file what "Nach ElageR speichern" does. local={rel: sha}, known=manifest files."""
    p = PushPlan()
    for rel in sorted(local):
        sha = local[rel]
        m = known.get(rel)
        r = remote.get(rel)
        if m is not None and sha == m.get("sha256"):
            if r is None:
                p.notes.append(f"{rel}: auf dem Server gelöscht – „Vom Server aktualisieren“ fragt, ob lokal löschen")
            elif r.etag != m.get("etag"):
                p.notes.append(f"{rel}: auf dem Server geändert – „Vom Server aktualisieren“ holt sie")
            else:
                p.unchanged += 1
        elif m is not None:
            if r is None:
                p.upload_new.append(rel)
                p.notes.append(f"{rel}: war auf dem Server gelöscht, lokal geändert – wieder hochgeladen")
            elif r.etag != m.get("etag"):
                p.conflicts.append((rel, "lokal und auf dem Server geändert"))
            else:
                p.upload_changed.append((rel, m.get("etag")))
        else:
            if r is None:
                p.upload_new.append(rel)
            else:
                p.both_new.append(rel)
    for rel in sorted(known):
        if rel in local:
            continue
        m = known[rel]
        r = remote.get(rel)
        if r is None:
            p.forget.append(rel)
        elif r.etag == m.get("etag"):
            p.delete_candidates.append((rel, r.etag))
        else:
            p.forget.append(rel)
            p.notes.append(f"{rel}: lokal gelöscht, aber auf dem Server geändert – nicht gelöscht")
    return p


@dataclass
class UpdatePlan:
    download: List[str] = field(default_factory=list)  # local missing or unchanged: overwrite
    conflicts: List[Tuple[str, str]] = field(default_factory=list)  # local modified: server copy alongside
    delete_candidates: List[str] = field(default_factory=list)  # deleted on server, unchanged here
    forget: List[str] = field(default_factory=list)
    notes: List[str] = field(default_factory=list)
    unchanged: int = 0


def plan_update(local: Dict[str, str], known: Dict[str, dict], remote: Dict[str, Entry]) -> UpdatePlan:
    """Decide per file what "Vom Server aktualisieren" does; never overwrite a local change."""
    p = UpdatePlan()
    for rel in sorted(remote):
        r = remote[rel]
        m = known.get(rel)
        sha = local.get(rel)
        if m is not None and r.etag == m.get("etag"):
            if sha is None:
                p.notes.append(f"{rel}: lokal gelöscht – „Nach ElageR speichern“ fragt, ob auf dem Server löschen")
            else:
                p.unchanged += 1
        elif sha is None:
            p.download.append(rel)
        elif m is not None and sha == m.get("sha256"):
            p.download.append(rel)
        elif m is None:
            p.conflicts.append((rel, "lokal und auf dem Server neu angelegt"))
        else:
            p.conflicts.append((rel, "lokal und auf dem Server geändert"))
    for rel in sorted(known):
        if rel in remote:
            continue
        sha = local.get(rel)
        if sha is None:
            p.forget.append(rel)
        elif sha == known[rel].get("sha256"):
            p.delete_candidates.append(rel)
        else:
            p.forget.append(rel)
            p.notes.append(f"{rel}: auf dem Server gelöscht, lokal geändert – bleibt, wird beim Speichern wieder hochgeladen")
    return p


def decide_deletes(candidates: List[str], confirm: Callable[[List[str]], bool]) -> List[str]:
    """Which of the candidates to delete: none without candidates, all or none as confirmed."""
    if not candidates:
        return []
    return list(candidates) if confirm(list(candidates)) else []


# ---------------------------------------------------------------- execution


def _entry_for(client: DavClient, path: str, data: bytes, etag: Optional[str]) -> Optional[Entry]:
    """Entry with the ETag of exactly these bytes: the one the server sent with them.

    Without one, a PROPFIND is only trusted if the size matches – a save by
    someone else in between must not be recorded as ours (it would later be
    overwritten silently). None: no trustworthy ETag.
    """
    if etag:
        return Entry(path, False, etag, len(data), None)
    entry = client.stat(path)
    if entry is None or entry.etag is None or entry.size != len(data):
        return None
    return entry


def _fetch_conflict_copy(client: DavClient, remote_dir: str, folder: str, rel: str, local_sha: Optional[str],
                         known: Dict[str, dict], report: Report, why: str) -> None:
    """Download the server version of rel without touching the local file.

    Same content on both sides: adopted into the manifest. Otherwise it is saved
    alongside as conflict copy and the manifest records the server's ETag with
    the *old* local hash: the conflict counts as seen, the next "Nach ElageR
    speichern" uploads the (merged) local file over exactly that server version.
    """
    path = remote_dir + "/" + rel
    try:
        data, etag = client.get(path)
        entry = _entry_for(client, path, data, etag)
    except DavError as e:
        if e.status in REFUSED:
            report.refused.append((rel, str(e.message)))
            return
        raise
    sha = sha256_bytes(data)
    if entry is None:
        # no ETag that surely belongs to these bytes: keep the copy, record nothing
        copy = conflict_name(rel)
        write_atomic(local_path(folder, copy), data)
        report.conflicts.append((rel, why, copy))
        return
    if local_sha is not None and sha == local_sha:
        known[rel] = file_record(entry, sha)
        report.adopted.append(rel)
        return
    copy = conflict_name(rel)
    write_atomic(local_path(folder, copy), data)
    old = known.get(rel) or {}
    known[rel] = file_record(entry, old.get("sha256") or "")
    report.conflicts.append((rel, why, copy))


def undo_replace(folder: str, manifest: dict, rel: str, old_data: bytes, old_rec: dict) -> str:
    """An update replaced a file KiCad could not reload: put the old bytes back.

    The server version goes alongside as conflict copy; the manifest keeps its
    ETag with the old base hash, as after any conflict. Returns the copy's name.
    """
    p = local_path(folder, rel)
    with open(p, "rb") as f:
        new = f.read()
    copy = conflict_name(rel)
    write_atomic(local_path(folder, copy), new)
    write_atomic(p, old_data)
    rec = dict(manifest["files"].get(rel) or {})
    rec["sha256"] = old_rec.get("sha256") or ""
    manifest["files"][rel] = rec
    save_manifest(folder, manifest)
    return copy


def _unblocked(d: dict, tree: RemoteTree) -> dict:
    """d without the paths that collide on the server (they are left alone on both sides)."""
    return {k: v for k, v in d.items() if not tree.is_blocked(k)}


def pull(client: DavClient, remote_dir: str, folder: str, user: str, sync_prl: bool = False) -> Report:
    """Download a remote project folder into an empty or new local folder."""
    report = Report()
    remote_dir = remote_dir.rstrip("/")
    if os.path.isdir(folder) and os.listdir(folder):
        raise ValueError(f"Der Ordner {folder} ist nicht leer – bitte einen leeren Ordner wählen")
    os.makedirs(folder, exist_ok=True)
    tree = scan_remote(client, remote_dir, sync_prl, report)
    files, dirs = tree.files, tree.dirs
    manifest = new_manifest(client, remote_dir, user)
    # written first and kept up to date: a pull that breaks off is finished by
    # "Vom Server aktualisieren" (files not yet in the manifest are fetched then)
    save_manifest(folder, manifest)
    try:
        for d in sorted(dirs):
            os.makedirs(local_path(folder, d), exist_ok=True)
        for n, rel in enumerate(sorted(files), 1):
            try:
                data, etag = client.get(remote_dir + "/" + rel)
            except DavError as e:
                if e.status in REFUSED:
                    report.refused.append((rel, e.message))
                    continue
                raise
            write_atomic(local_path(folder, rel), data)
            manifest["files"][rel] = file_record(_fetched(files[rel], data, etag), sha256_bytes(data))
            report.downloaded.append(rel)
            if n % 20 == 0:
                save_manifest(folder, manifest)
    finally:
        save_manifest(folder, manifest)
    return report


def update(client: DavClient, folder: str, manifest: dict, sync_prl: bool,
           confirm_local_delete: Callable[[List[str]], bool], protect: Optional[Set[str]] = None) -> Report:
    """Bring remote changes into a synced folder; local changes are never overwritten.

    protect: files treated as locally modified even if unchanged on disk (open in
    KiCad and not saved/reloaded): a new server version goes alongside.
    """
    protect = protect or set()
    report = Report()
    remote_dir = manifest["remote_path"].rstrip("/")
    known: Dict[str, dict] = manifest["files"]
    tree = scan_remote(client, remote_dir, sync_prl, report)
    remote = tree.files
    local = _unblocked(scan_local(folder, sync_prl, report), tree)
    plan = plan_update(local, _unblocked(known, tree), remote)
    report.unchanged = plan.unchanged
    report.notes.extend(plan.notes)

    for rel in plan.download:
        try:
            data, etag = client.get(remote_dir + "/" + rel)
        except DavError as e:
            if e.status in REFUSED:
                report.refused.append((rel, e.message))
                continue
            raise
        fetched = _fetched(remote[rel], data, etag)
        # re-check right before writing: KiCad may have saved meanwhile
        p = local_path(folder, rel)
        changed = os.path.isfile(p) and sha256_file(p) != local.get(rel)
        if changed or (rel in protect and os.path.isfile(p)):
            copy = conflict_name(rel)
            write_atomic(local_path(folder, copy), data)
            old = known.get(rel) or {}
            known[rel] = file_record(fetched, old.get("sha256") or "")
            report.conflicts.append((rel, "lokal gerade geändert" if changed else "in KiCad geöffnet", copy))
            continue
        write_atomic(p, data)
        known[rel] = file_record(fetched, sha256_bytes(data))
        report.downloaded.append(rel)

    for rel, why in plan.conflicts:
        _fetch_conflict_copy(client, remote_dir, folder, rel, local.get(rel), known, report, why)

    for rel in plan.forget:
        known.pop(rel, None)
    chosen = decide_deletes(plan.delete_candidates, confirm_local_delete)
    for rel in plan.delete_candidates:
        if rel in chosen:
            try:
                os.remove(local_path(folder, rel))
                report.deleted_local.append(rel)
            except FileNotFoundError:
                pass
        else:
            report.notes.append(f"{rel}: auf dem Server gelöscht, lokal behalten – wird beim Speichern wieder hochgeladen")
        known.pop(rel, None)

    save_manifest(folder, manifest)
    return report


def _ensure_remote_dirs(client: DavClient, remote_dir: str, rels: List[str], have: Set[str]) -> Dict[str, str]:
    """MKCOL every missing parent folder of rels. Returns {dir rel: error} for refused folders."""
    need: Set[str] = set()
    for rel in rels:
        parts = rel.split("/")[:-1]
        for i in range(1, len(parts) + 1):
            need.add("/".join(parts[:i]))
    failed: Dict[str, str] = {}
    for d in sorted(need - have, key=lambda s: (s.count("/"), s)):
        parent = d.rpartition("/")[0]
        if parent and parent in failed:
            failed[d] = failed[parent]
            continue
        try:
            client.mkcol(remote_dir + "/" + d)
            have.add(d)
        except DavError as e:
            if e.status in (401,) or e.status == 0:
                raise
            failed[d] = e.message
    return failed


def push(client: DavClient, folder: str, manifest: dict, sync_prl: bool,
         confirm_remote_delete: Callable[[List[str]], bool]) -> Report:
    """Upload local changes; a file changed on the server meanwhile is never overwritten."""
    report = Report()
    remote_dir = manifest["remote_path"].rstrip("/")
    known: Dict[str, dict] = manifest["files"]
    tree = scan_remote(client, remote_dir, sync_prl, report)
    remote, rdirs = tree.files, tree.dirs
    local = _unblocked(scan_local(folder, sync_prl, report), tree)
    plan = plan_push(local, _unblocked(known, tree), remote)
    report.unchanged = plan.unchanged
    report.notes.extend(plan.notes)

    uploads: List[Tuple[str, Optional[str], bool]] = [(r, et, False) for r, et in plan.upload_changed]
    uploads += [(r, None, True) for r in plan.upload_new]
    # a conflict copy still lying next to a file: not merged yet, so not uploaded
    pending = pending_conflicts(folder)
    held = [u for u in uploads if u[0] in pending]
    uploads = [u for u in uploads if u[0] not in pending]
    for rel, _, _ in held:
        report.conflicts.append((rel, "Konfliktkopie liegt noch daneben – nicht hochgeladen. Erst zusammenführen "
                                      "und die Kopie löschen", pending[rel]))
    failed_dirs = _ensure_remote_dirs(client, remote_dir, [u[0] for u in uploads], rdirs)

    for rel, etag, is_new in uploads:
        parent = rel.rpartition("/")[0]
        if parent in failed_dirs:
            report.refused.append((rel, f"Ordner nicht angelegt: {failed_dirs[parent]}"))
            continue
        p = local_path(folder, rel)
        with open(p, "rb") as f:
            data = f.read()
        sha = sha256_bytes(data)
        path = remote_dir + "/" + rel
        try:
            _, put_etag = client.put(path, data, if_match=None if is_new else etag, if_none_match=is_new)
        except DavError as e:
            if e.status == 412:
                why = "auf dem Server neu angelegt" if is_new else "auf dem Server geändert"
                _fetch_conflict_copy(client, remote_dir, folder, rel, sha, known, report, why)
                continue
            if e.status in (401,) or e.status == 0:
                raise
            report.refused.append((rel, e.message))
            continue
        # the ETag from the PUT response belongs to exactly our bytes
        entry = _entry_for(client, path, data, put_etag)
        if entry is None:
            report.notes.append(f"{rel}: hochgeladen, aber ohne sicheres ETag – beim nächsten Abgleich prüfen")
            known.pop(rel, None)
        else:
            known[rel] = file_record(entry, sha)
        report.uploaded.append(rel)

    for rel, why in plan.conflicts:
        _fetch_conflict_copy(client, remote_dir, folder, rel, local.get(rel), known, report, why)

    for rel in plan.both_new:
        _fetch_conflict_copy(client, remote_dir, folder, rel, local.get(rel), known, report,
                             "lokal und auf dem Server neu angelegt")

    for rel in plan.forget:
        known.pop(rel, None)
    etags = dict(plan.delete_candidates)
    chosen = decide_deletes([r for r, _ in plan.delete_candidates], confirm_remote_delete)
    for rel, _ in plan.delete_candidates:
        if rel not in chosen:
            report.notes.append(f"{rel}: lokal gelöscht, auf dem Server behalten – „Vom Server aktualisieren“ holt sie zurück")
            known.pop(rel, None)
            continue
        try:
            client.delete(remote_dir + "/" + rel, if_match=etags[rel])
            report.deleted_remote.append(rel)
            known.pop(rel, None)
        except DavError as e:
            if e.status == 404:
                known.pop(rel, None)
            elif e.status == 412:
                report.conflicts.append((rel, "auf dem Server geändert – nicht gelöscht", None))
                known.pop(rel, None)
            elif e.status in (401,) or e.status == 0:
                raise
            else:
                report.refused.append((rel, e.message))

    save_manifest(folder, manifest)
    return report
