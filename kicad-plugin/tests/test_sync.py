# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Sync logic against the in-process fake WebDAV server (dummy files in temp dirs only)."""

import json
import os
import shutil
import tempfile
import unittest

from elager_sync import sync
from elager_sync.davclient import (AuthError, DavClient, DavError, Entry, InsecureUrlError, check_server_url,
                                   parse_multistatus)

from .fake_dav import FakeDav

P = "/dav/projects/Verstärker"  # non-ASCII on purpose: percent-encoding on the wire

DUMMY = {
    "amp.kicad_pro": b'{"dummy": "project"}\n',
    "amp.kicad_pcb": b"(dummy board v1)\n",
    "amp.kicad_sch": b"(dummy schematic v1)\n",
    "amp.kicad_prl": b'{"dummy": "local view"}\n',
    "fp-info-cache": b"cache\n",
    "~amp.kicad_pcb.lck": b"lock\n",
    "_autosave-amp.kicad_pcb": b"autosave\n",
    "#auto_saved_files#": b"list\n",
    "amp-backups/amp-2026-12-01.zip": b"PK\x03\x04dummy",
    ".git/HEAD": b"ref: refs/heads/main\n",
    ".hidden": b"x",
    "lib/amp.kicad_sym": b"(dummy symbols)\n",
    "lib/Gehäuse plan.pdf": b"%PDF-1.4 dummy",
}
SYNCED = {"amp.kicad_pro", "amp.kicad_pcb", "amp.kicad_sch", "lib/amp.kicad_sym", "lib/Gehäuse plan.pdf"}


def read(path):
    with open(path, "rb") as f:
        return f.read()


def write(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


def no(_files):
    return False


def yes(_files):
    return True


class SyncTest(unittest.TestCase):
    def setUp(self):
        self.dav = FakeDav().__enter__()
        self.store = self.dav.store
        for rel, data in DUMMY.items():
            self.store.put(f"{P}/{rel}", data)
        self.tmp = tempfile.mkdtemp(prefix="elager-kicad-test-")
        self.local = os.path.join(self.tmp, "Verstärker")
        self.client = DavClient(self.dav.url, "anna", "geheim")

    def tearDown(self):
        self.client.close()
        self.dav.__exit__(None, None, None)
        shutil.rmtree(self.tmp, ignore_errors=True)

    def lp(self, rel):
        return os.path.join(self.local, *rel.split("/"))

    def manifest(self):
        return sync.load_manifest(self.local)

    def pull(self):
        return sync.pull(self.client, P, self.local, "anna")

    def local_files(self):
        out = set()
        for d, _, names in os.walk(self.local):
            for n in names:
                out.add(os.path.relpath(os.path.join(d, n), self.local).replace(os.sep, "/"))
        return out

    # ------------------------------------------------------------ pull

    def test_pull_downloads_synced_files_and_writes_manifest(self):
        r = self.pull()
        self.assertEqual(set(r.downloaded), SYNCED)
        self.assertEqual(self.local_files(), SYNCED | {sync.MANIFEST})
        for rel in SYNCED:
            self.assertEqual(read(self.lp(rel)), DUMMY[rel], rel)
        m = self.manifest()
        self.assertEqual(m["remote_path"], P)
        self.assertEqual(m["user"], "anna")
        self.assertTrue(m["remote_url"].endswith("/dav/projects/Verst%C3%A4rker/"))
        rec = m["files"]["amp.kicad_pcb"]
        self.assertEqual(rec["etag"], self.store.etag(f"{P}/amp.kicad_pcb"))
        self.assertEqual(rec["size"], len(DUMMY["amp.kicad_pcb"]))
        self.assertEqual(rec["sha256"], sync.sha256_bytes(DUMMY["amp.kicad_pcb"]))
        self.assertIsNotNone(rec["mtime"])
        # no write request at all
        self.assertFalse(self.dav.requests("PUT") or self.dav.requests("DELETE") or self.dav.requests("MKCOL"))

    def test_pull_with_prl_setting(self):
        sync.pull(self.client, P, self.local, "anna", sync_prl=True)
        self.assertIn("amp.kicad_prl", self.local_files())

    def test_pull_refuses_non_empty_folder(self):
        write(self.lp("other.txt"), b"x")
        with self.assertRaises(ValueError):
            self.pull()

    def test_pull_reports_forbidden_file(self):
        self.dav.forbidden.add(f"{P}/lib/amp.kicad_sym")
        r = self.pull()
        self.assertEqual([x[0] for x in r.refused], ["lib/amp.kicad_sym"])
        self.assertNotIn("lib/amp.kicad_sym", self.manifest()["files"])

    # ------------------------------------------------------------ push

    def test_push_changed_uses_if_match(self):
        self.pull()
        old = self.store.etag(f"{P}/amp.kicad_pcb")
        write(self.lp("amp.kicad_pcb"), b"(dummy board v2)\n")
        r = sync.push(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r.uploaded, ["amp.kicad_pcb"])
        self.assertEqual(r.conflicts, [])
        self.assertEqual(self.store.data(f"{P}/amp.kicad_pcb"), b"(dummy board v2)\n")
        (path, headers), = self.dav.requests("PUT")
        self.assertEqual(path, f"{P}/amp.kicad_pcb")
        self.assertEqual(headers.get("If-Match"), old)
        self.assertNotIn("Origin", headers)
        m = self.manifest()
        self.assertEqual(m["files"]["amp.kicad_pcb"]["etag"], self.store.etag(f"{P}/amp.kicad_pcb"))
        # a second push has nothing to do
        r2 = sync.push(self.client, self.local, m, False, no)
        self.assertEqual(r2.uploaded, [])
        self.assertEqual(r2.unchanged, len(SYNCED))

    def test_push_new_file_in_new_folder(self):
        self.pull()
        write(self.lp("fab/gerber/amp-F_Cu.gbr"), b"G04 dummy*\n")
        r = sync.push(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r.uploaded, ["fab/gerber/amp-F_Cu.gbr"])
        self.assertEqual([p for p, _ in self.dav.requests("MKCOL")], [f"{P}/fab", f"{P}/fab/gerber"])
        (path, headers), = self.dav.requests("PUT")
        self.assertEqual(headers.get("If-None-Match"), "*")
        self.assertNotIn("If-Match", headers)
        self.assertEqual(self.store.data(f"{P}/fab/gerber/amp-F_Cu.gbr"), b"G04 dummy*\n")

    def test_push_skips_lock_backup_autosave_prl_and_conflict_copies(self):
        self.pull()
        for rel in ("~amp.kicad_sch.lck", "amp-backups/new.zip", "_autosave-amp.kicad_sch", "amp.kicad_prl",
                    "fp-info-cache", "#auto_saved_files#", ".local/x", "amp.server-20261211-101010.kicad_pcb"):
            write(self.lp(rel), b"local only")
        r = sync.push(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r.uploaded, [])
        self.assertEqual(self.dav.requests("PUT"), [])
        skipped = {rel for rel, _ in r.skipped}
        self.assertIn("~amp.kicad_sch.lck", skipped)
        self.assertIn("amp-backups/", skipped)
        self.assertIn("amp.server-20261211-101010.kicad_pcb", skipped)

    def test_push_conflict_when_server_changed(self):
        self.pull()
        self.store.put(f"{P}/amp.kicad_pcb", b"(board changed by bob)\n")
        write(self.lp("amp.kicad_pcb"), b"(board changed by anna)\n")
        r = sync.push(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r.uploaded, [])
        self.assertEqual(self.dav.requests("PUT"), [])
        self.assertEqual(len(r.conflicts), 1)
        rel, _, copy = r.conflicts[0]
        self.assertEqual(rel, "amp.kicad_pcb")
        self.assertRegex(copy, r"^amp\.server-\d{8}-\d{6}\.kicad_pcb$")
        self.assertEqual(read(self.lp(copy)), b"(board changed by bob)\n")
        self.assertEqual(read(self.lp("amp.kicad_pcb")), b"(board changed by anna)\n")
        self.assertEqual(self.store.data(f"{P}/amp.kicad_pcb"), b"(board changed by bob)\n")
        # conflict seen: after merging, the next push uploads over exactly bob's version
        os.remove(self.lp(copy))
        r2 = sync.push(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r2.uploaded, ["amp.kicad_pcb"])
        self.assertEqual(self.store.data(f"{P}/amp.kicad_pcb"), b"(board changed by anna)\n")

    def test_push_412_race(self):
        self.pull()
        write(self.lp("amp.kicad_sch"), b"(schematic by anna)\n")

        def sneak(method, path):
            if method == "PUT" and path.endswith("amp.kicad_sch") and not getattr(self, "_done", False):
                self._done = True
                self.store.put(path, b"(schematic by bob)\n")

        self.dav.before = sneak
        r = sync.push(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r.uploaded, [])
        self.assertEqual(len(r.conflicts), 1)
        self.assertEqual(self.store.data(f"{P}/amp.kicad_sch"), b"(schematic by bob)\n")
        self.assertEqual(read(self.lp(r.conflicts[0][2])), b"(schematic by bob)\n")
        self.assertEqual(read(self.lp("amp.kicad_sch")), b"(schematic by anna)\n")

    def test_push_new_on_both_sides(self):
        self.pull()
        self.store.put(f"{P}/same.txt", b"same")
        self.store.put(f"{P}/diff.txt", b"bob")
        write(self.lp("same.txt"), b"same")
        write(self.lp("diff.txt"), b"anna")
        r = sync.push(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r.adopted, ["same.txt"])
        self.assertEqual([c[0] for c in r.conflicts], ["diff.txt"])
        self.assertEqual(self.store.data(f"{P}/diff.txt"), b"bob")

    def test_push_403_is_reported_not_fatal(self):
        self.pull()
        self.dav.forbidden.add(f"{P}/amp.kicad_pro")
        write(self.lp("amp.kicad_pro"), b'{"dummy": 2}\n')
        write(self.lp("amp.kicad_pcb"), b"(dummy board v2)\n")
        r = sync.push(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r.uploaded, ["amp.kicad_pcb"])
        self.assertEqual(r.refused, [("amp.kicad_pro", "Dieser Pfad ist über WebDAV gesperrt")])
        self.assertFalse(r.ok)

    def test_push_403_on_folder(self):
        self.pull()
        self.dav.forbidden.add(f"{P}/out")
        write(self.lp("out/a.txt"), b"a")
        write(self.lp("out/b/c.txt"), b"c")
        r = sync.push(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(sorted(x[0] for x in r.refused), ["out/a.txt", "out/b/c.txt"])

    def test_push_local_delete_declined(self):
        self.pull()
        os.remove(self.lp("lib/amp.kicad_sym"))
        asked = []
        r = sync.push(self.client, self.local, self.manifest(), False, lambda f: asked.append(f) or False)
        self.assertEqual(asked, [["lib/amp.kicad_sym"]])
        self.assertEqual(self.dav.requests("DELETE"), [])
        self.assertIsNotNone(self.store.data(f"{P}/lib/amp.kicad_sym"))
        self.assertNotIn("lib/amp.kicad_sym", self.manifest()["files"])
        # the next update brings it back
        r2 = sync.update(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r2.downloaded, ["lib/amp.kicad_sym"])
        self.assertEqual(r.deleted_remote, [])

    def test_push_local_delete_confirmed(self):
        self.pull()
        os.remove(self.lp("lib/amp.kicad_sym"))
        etag = self.store.etag(f"{P}/lib/amp.kicad_sym")
        r = sync.push(self.client, self.local, self.manifest(), False, yes)
        self.assertEqual(r.deleted_remote, ["lib/amp.kicad_sym"])
        (path, headers), = self.dav.requests("DELETE")
        self.assertEqual(headers.get("If-Match"), etag)
        self.assertIsNone(self.store.data(f"{P}/lib/amp.kicad_sym"))
        self.assertNotIn("lib/amp.kicad_sym", self.manifest()["files"])

    def test_push_local_delete_but_server_changed_is_not_offered(self):
        self.pull()
        os.remove(self.lp("lib/amp.kicad_sym"))
        self.store.put(f"{P}/lib/amp.kicad_sym", b"(symbols by bob)\n")
        asked = []
        sync.push(self.client, self.local, self.manifest(), False, lambda f: asked.append(f) or True)
        self.assertEqual(asked, [])
        self.assertEqual(self.dav.requests("DELETE"), [])

    # ------------------------------------------------------------ update

    def test_update_downloads_remote_change_when_local_unchanged(self):
        self.pull()
        self.store.put(f"{P}/amp.kicad_sch", b"(schematic v2 by bob)\n")
        self.store.put(f"{P}/docs/readme.txt", b"neu")
        r = sync.update(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(sorted(r.downloaded), ["amp.kicad_sch", "docs/readme.txt"])
        self.assertEqual(read(self.lp("amp.kicad_sch")), b"(schematic v2 by bob)\n")
        self.assertEqual(self.manifest()["files"]["amp.kicad_sch"]["etag"], self.store.etag(f"{P}/amp.kicad_sch"))
        self.assertEqual(self.dav.requests("PUT"), [])

    def test_update_never_overwrites_local_change(self):
        self.pull()
        self.store.put(f"{P}/amp.kicad_pcb", b"(board by bob)\n")
        write(self.lp("amp.kicad_pcb"), b"(board by anna)\n")
        r = sync.update(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r.downloaded, [])
        self.assertEqual(read(self.lp("amp.kicad_pcb")), b"(board by anna)\n")
        self.assertEqual(read(self.lp(r.conflicts[0][2])), b"(board by bob)\n")
        # seen: the next push uploads anna's merged file over bob's version
        r2 = sync.push(self.client, self.local, self.manifest(), False, no)
        self.assertEqual(r2.uploaded, ["amp.kicad_pcb"])

    def test_update_remote_delete_asks_before_local_delete(self):
        self.pull()
        del self.store.files[f"{P}/lib/Gehäuse plan.pdf"]
        r = sync.update(self.client, self.local, self.manifest(), False, no)
        self.assertTrue(os.path.exists(self.lp("lib/Gehäuse plan.pdf")))
        self.assertEqual(r.deleted_local, [])
        self.store.put(f"{P}/lib/amp.kicad_sym", b"x")  # unrelated
        del self.store.files[f"{P}/amp.kicad_sch"]
        r2 = sync.update(self.client, self.local, self.manifest(), False, yes)
        self.assertEqual(r2.deleted_local, ["amp.kicad_sch"])
        self.assertFalse(os.path.exists(self.lp("amp.kicad_sch")))

    def test_update_remote_delete_keeps_locally_changed_file(self):
        self.pull()
        del self.store.files[f"{P}/amp.kicad_sch"]
        write(self.lp("amp.kicad_sch"), b"(changed)\n")
        asked = []
        sync.update(self.client, self.local, self.manifest(), False, lambda f: asked.append(f) or True)
        self.assertEqual(asked, [])
        self.assertEqual(read(self.lp("amp.kicad_sch")), b"(changed)\n")

    # ------------------------------------------------------------ client

    def test_wrong_password(self):
        c = DavClient(self.dav.url, "anna", "falsch")
        with self.assertRaises(AuthError):
            c.propfind("/dav/", 0)
        c.close()

    def test_list_dir_and_stat(self):
        names = [e.path for e in self.client.list_dir("/dav/projects")]
        self.assertEqual(names, [P])
        e = self.client.stat(f"{P}/lib/Gehäuse plan.pdf")
        self.assertFalse(e.is_dir)
        self.assertEqual(e.size, len(DUMMY["lib/Gehäuse plan.pdf"]))
        self.assertIsNone(self.client.stat(f"{P}/nope"))

    def test_mkcol_existing(self):
        self.assertFalse(self.client.mkcol(f"{P}/lib"))
        with self.assertRaises(DavError):
            self.client.mkcol(f"{P}/a/b")  # parent missing: 409


class PureTest(unittest.TestCase):
    def test_skip_rules(self):
        skipped = ["~board.kicad_pcb.lck", "board-backups/x.zip", "a/board-backups/x.zip", ".git/HEAD", ".local",
                   "sub/.DS_Store", "fp-info-cache", "_autosave-board.kicad_pcb", "#auto_saved_files#",
                   "board.kicad_prl", ".elager-sync.json", "board.server-20261211-142233.kicad_pcb",
                   ".x.elager-tmp", "a/../b"]
        for rel in skipped:
            self.assertTrue(sync.is_skipped(rel), rel)
        for rel in ["board.kicad_pcb", "board.kicad_pro", "lib/x.kicad_sym", "fp.pretty/R.kicad_mod",
                    "backups/old.zip", "Gehäuse plan.pdf", "server-notes.txt"]:
            self.assertFalse(sync.is_skipped(rel), rel)
        self.assertFalse(sync.is_skipped("board.kicad_prl", sync_prl=True))
        self.assertTrue(sync.is_skipped("board-backups", is_dir=True))
        self.assertFalse(sync.is_skipped("board-backups"))  # a *file* of that name is fine

    def test_conflict_name(self):
        self.assertEqual(sync.conflict_name("a/b.kicad_pcb", "20261211-101010"), "a/b.server-20261211-101010.kicad_pcb")
        self.assertEqual(sync.conflict_name("fp-lib-table", "20261211-101010"), "fp-lib-table.server-20261211-101010")
        self.assertEqual(sync.conflict_name("x.tar.gz", "20261211-101010"), "x.tar.server-20261211-101010.gz")
        self.assertTrue(sync.is_skipped(sync.conflict_name("fp-lib-table")))

    def test_decide_deletes(self):
        calls = []
        self.assertEqual(sync.decide_deletes([], lambda f: calls.append(f) or True), [])
        self.assertEqual(calls, [])  # nothing to delete: no question
        self.assertEqual(sync.decide_deletes(["a", "b"], lambda f: calls.append(f) or True), ["a", "b"])
        self.assertEqual(calls, [["a", "b"]])
        self.assertEqual(sync.decide_deletes(["a"], lambda f: False), [])

    def test_plan_push(self):
        e = lambda t: Entry("/x", False, t)  # noqa: E731
        known = {"same": {"sha256": "1", "etag": "A"}, "mine": {"sha256": "1", "etag": "A"},
                 "both": {"sha256": "1", "etag": "A"}, "gone": {"sha256": "1", "etag": "A"},
                 "gone-changed": {"sha256": "1", "etag": "A"}, "gone-both": {"sha256": "1", "etag": "A"}}
        local = {"same": "1", "mine": "2", "both": "2", "new": "9"}
        remote = {"same": e("A"), "mine": e("A"), "both": e("B"), "gone": e("A"), "gone-changed": e("B")}
        p = sync.plan_push(local, known, remote)
        self.assertEqual(p.upload_changed, [("mine", "A")])
        self.assertEqual(p.upload_new, ["new"])
        self.assertEqual(p.conflicts, [("both", "lokal und auf dem Server geändert")])
        self.assertEqual(p.delete_candidates, [("gone", "A")])
        self.assertEqual(sorted(p.forget), ["gone-both", "gone-changed"])
        self.assertEqual(p.unchanged, 1)

    def test_plan_update(self):
        e = lambda t: Entry("/x", False, t)  # noqa: E731
        known = {"same": {"sha256": "1", "etag": "A"}, "theirs": {"sha256": "1", "etag": "A"},
                 "both": {"sha256": "1", "etag": "A"}, "rdel": {"sha256": "1", "etag": "A"},
                 "rdel-mine": {"sha256": "1", "etag": "A"}}
        local = {"same": "1", "theirs": "1", "both": "2", "rdel": "1", "rdel-mine": "2", "newboth": "5"}
        remote = {"same": e("A"), "theirs": e("B"), "both": e("B"), "new": e("C"), "newboth": e("D")}
        p = sync.plan_update(local, known, remote)
        self.assertEqual(p.download, ["new", "theirs"])
        self.assertEqual([c[0] for c in p.conflicts], ["both", "newboth"])
        self.assertEqual(p.delete_candidates, ["rdel"])
        self.assertEqual(p.forget, ["rdel-mine"])

    def test_check_server_url(self):
        self.assertEqual(check_server_url("https://elager.example.org/")[1:], ("elager.example.org", 443, ""))
        self.assertEqual(check_server_url("http://127.0.0.1:8080")[2], 8080)
        check_server_url("http://localhost:1")
        check_server_url("http://[::1]:1")
        for bad in ("http://elager.example.org", "http://192.0.2.1", "ftp://x", "elager.example.org"):
            with self.assertRaises(InsecureUrlError, msg=bad):
                check_server_url(bad)

    def test_parse_multistatus_strips_base_and_decodes(self):
        body = (b'<?xml version="1.0"?><D:multistatus xmlns:D="DAV:"><D:response>'
                b"<D:href>https://h/elager/dav/p/Verst%C3%A4rker/</D:href><D:propstat><D:prop>"
                b"<D:resourcetype><D:collection/></D:resourcetype></D:prop>"
                b"<D:status>HTTP/1.1 200 OK</D:status></D:propstat></D:response></D:multistatus>")
        (e,) = parse_multistatus(body, "/elager")
        self.assertEqual(e.path, "/dav/p/Verstärker")
        self.assertTrue(e.is_dir)

    def test_safe_rel(self):
        for ok in ("a", "a/b.txt", "Gehäuse plan.pdf"):
            self.assertTrue(sync.safe_rel(ok))
        for bad in ("", "/a", "a/../b", "a\\b", "c:x", "a//b"):
            self.assertFalse(sync.safe_rel(bad), bad)

    def test_manifest_round_trip(self):
        d = tempfile.mkdtemp(prefix="elager-kicad-test-")
        try:
            sync.save_manifest(d, {"remote_path": "/dav/p", "files": {"a": {"etag": '"1"'}}})
            m = sync.load_manifest(d)
            self.assertEqual(m["files"]["a"]["etag"], '"1"')
            self.assertEqual(m["format"], 1)
            with open(os.path.join(d, sync.MANIFEST), "w") as f:
                json.dump({"files": []}, f)
            with self.assertRaises(ValueError):
                sync.load_manifest(d)
        finally:
            shutil.rmtree(d)


if __name__ == "__main__":
    unittest.main()
