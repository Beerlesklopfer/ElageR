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
import time
from dataclasses import dataclass, field
from typing import Callable, Dict, List, Optional, Set, Tuple

from .davclient import DavClient, DavError, Entry

MANIFEST = ".elager-sync.json"
MANIFEST_FORMAT = 1

# conflict copies made by this plugin: never uploaded
CONFLICT_RE = re.compile(r"\.server-\d{8}-\d{6}(\.|$)")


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


def safe_rel(rel: str) -> bool:
    """A relative path that stays inside its folder on every OS."""
    if not rel or rel.startswith("/") or "\\" in rel or "\x00" in rel:
        return False
    for seg in rel.split("/"):
        if seg in ("", ".", "..") or ":" in seg:
            return False
    return True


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
            rel = reldir + fn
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


def scan_remote(
    client: DavClient, remote_dir: str, sync_prl: bool = False, report: Optional[Report] = None
) -> Tuple[Dict[str, Entry], Set[str]]:
    """All synced files below remote_dir: ({rel: Entry}, {rel dirs})."""
    base = remote_dir.rstrip("/")
    files: Dict[str, Entry] = {}
    dirs: Set[str] = set()
    todo = [""]
    while todo:
        reldir = todo.pop()
        for e in client.list_dir(base + ("/" + reldir if reldir else "")):
            if not e.path.startswith(base + "/"):
                continue
            rel = e.path[len(base) + 1:]
            if not safe_rel(rel):
                continue
            why = skip_reason(rel, e.is_dir, sync_prl)
            if why is not None:
                if report is not None and why != "versteckt":
                    report.skipped.append((rel + ("/" if e.is_dir else ""), why))
                continue
            if e.is_dir:
                dirs.add(rel)
                todo.append(rel)
            else:
                files[rel] = e
    return files, dirs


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
        # the ETag of exactly these bytes; PROPFIND only if the server sent none
        entry = Entry(path, False, etag, len(data), None) if etag else client.stat(path)
    except DavError as e:
        if e.status in (403, 404):
            report.refused.append((rel, str(e.message)))
            return
        raise
    if entry is None:
        return
    sha = sha256_bytes(data)
    if local_sha is not None and sha == local_sha:
        known[rel] = file_record(entry, sha)
        report.adopted.append(rel)
        return
    copy = conflict_name(rel)
    write_atomic(local_path(folder, copy), data)
    old = known.get(rel) or {}
    known[rel] = file_record(entry, old.get("sha256") or "")
    report.conflicts.append((rel, why, copy))


def pull(client: DavClient, remote_dir: str, folder: str, user: str, sync_prl: bool = False) -> Report:
    """Download a remote project folder into an empty or new local folder."""
    report = Report()
    remote_dir = remote_dir.rstrip("/")
    if os.path.isdir(folder) and os.listdir(folder):
        raise ValueError(f"Der Ordner {folder} ist nicht leer – bitte einen leeren Ordner wählen")
    os.makedirs(folder, exist_ok=True)
    files, dirs = scan_remote(client, remote_dir, sync_prl, report)
    manifest = new_manifest(client, remote_dir, user)
    for d in sorted(dirs):
        os.makedirs(local_path(folder, d), exist_ok=True)
    for rel in sorted(files):
        try:
            data, etag = client.get(remote_dir + "/" + rel)
        except DavError as e:
            if e.status in (403, 404):
                report.refused.append((rel, e.message))
                continue
            raise
        write_atomic(local_path(folder, rel), data)
        manifest["files"][rel] = file_record(_fetched(files[rel], data, etag), sha256_bytes(data))
        report.downloaded.append(rel)
    save_manifest(folder, manifest)
    return report


def update(client: DavClient, folder: str, manifest: dict, sync_prl: bool,
           confirm_local_delete: Callable[[List[str]], bool]) -> Report:
    """Bring remote changes into a synced folder; local changes are never overwritten."""
    report = Report()
    remote_dir = manifest["remote_path"].rstrip("/")
    known: Dict[str, dict] = manifest["files"]
    remote, _ = scan_remote(client, remote_dir, sync_prl, report)
    local = scan_local(folder, sync_prl, report)
    plan = plan_update(local, known, remote)
    report.unchanged = plan.unchanged
    report.notes.extend(plan.notes)

    for rel in plan.download:
        try:
            data, etag = client.get(remote_dir + "/" + rel)
        except DavError as e:
            if e.status in (403, 404):
                report.refused.append((rel, e.message))
                continue
            raise
        fetched = _fetched(remote[rel], data, etag)
        # re-check right before writing: KiCad may have saved meanwhile
        p = local_path(folder, rel)
        if os.path.isfile(p) and sha256_file(p) != local.get(rel):
            copy = conflict_name(rel)
            write_atomic(local_path(folder, copy), data)
            old = known.get(rel) or {}
            known[rel] = file_record(fetched, old.get("sha256") or "")
            report.conflicts.append((rel, "lokal gerade geändert", copy))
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
    remote, rdirs = scan_remote(client, remote_dir, sync_prl, report)
    local = scan_local(folder, sync_prl, report)
    plan = plan_push(local, known, remote)
    report.unchanged = plan.unchanged
    report.notes.extend(plan.notes)

    uploads: List[Tuple[str, Optional[str], bool]] = [(r, et, False) for r, et in plan.upload_changed]
    uploads += [(r, None, True) for r in plan.upload_new]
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
            client.put(path, data, if_match=None if is_new else etag, if_none_match=is_new)
        except DavError as e:
            if e.status == 412:
                why = "auf dem Server neu angelegt" if is_new else "auf dem Server geändert"
                _fetch_conflict_copy(client, remote_dir, folder, rel, sha, known, report, why)
                continue
            if e.status in (401,) or e.status == 0:
                raise
            report.refused.append((rel, e.message))
            continue
        entry = client.stat(path)
        if entry is None or entry.etag is None:
            report.notes.append(f"{rel}: hochgeladen, aber ohne ETag – beim nächsten Abgleich prüfen")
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
