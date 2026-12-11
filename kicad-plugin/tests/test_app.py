# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""The actions with a scripted UI (no toolkit, no KiCad) against the fake server."""

import os
import shutil
import tempfile
import unittest
from unittest import mock

from elager_sync import app, config, sync
from elager_sync.davclient import Entry
from elager_sync.gui import UI

from .fake_dav import FakeDav

P = "/dav/projects/amp"


class ScriptedUI(UI):
    """Answers from a script; records everything shown."""

    name = "script"

    def __init__(self, picks=(), yes=(), password="geheim", dirs=()):
        self.picks = list(picks)  # substrings of the item to choose, in order
        self.yes = list(yes)  # answers to ask_yes_no, in order (default: False)
        self.password = password
        self.dirs = list(dirs)
        self.shown = []

    def info(self, text, title="ElageR"):
        self.shown.append(("info", text))

    def error(self, text, title="ElageR"):
        self.shown.append(("error", text))

    def show_report(self, text, title="ElageR"):
        self.shown.append(("report", text))

    def ask_yes_no(self, text, title="ElageR", default=True):
        self.shown.append(("ask", text))
        return self.yes.pop(0) if self.yes else False

    def ask_text(self, prompt, title="ElageR", default="", secret=False):
        return self.password if secret else default

    def choose(self, prompt, items, title="ElageR"):
        want = self.picks.pop(0)
        for i, it in enumerate(items):
            if want in it:
                return i
        raise AssertionError(f"{want!r} not in {items}")

    def choose_dir(self, prompt, initial=""):
        return self.dirs.pop(0) if self.dirs else None


class AppTest(unittest.TestCase):
    def setUp(self):
        self.dav = FakeDav().__enter__()
        self.dav.store.put(f"{P}/amp.kicad_pro", b"{}\n")
        self.dav.store.put(f"{P}/amp.kicad_pcb", b"(dummy)\n")
        self.dav.store.mkdirs("/dav/projects/empty")
        self.tmp = tempfile.mkdtemp(prefix="elager-kicad-test-")
        self.env = mock.patch.dict(os.environ, {"ELAGER_KICAD_CONFIG_DIR": os.path.join(self.tmp, "cfg")})
        self.env.start()
        # never touch the real OS keyring from tests
        self.kr = mock.patch.object(config, "_keyring", return_value=None)
        self.kr.start()
        config.save_settings(config.Settings(self.dav.url, "anna", os.path.join(self.tmp, "ws")))

    def tearDown(self):
        self.kr.stop()
        self.env.stop()
        self.dav.__exit__(None, None, None)
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_pull_browse_then_push_and_update(self):
        ui = ScriptedUI(picks=["projects/", "amp/", "Dieses Projekt holen", os.path.join(self.tmp, "ws")])
        app.action_pull(ui)
        local = os.path.join(self.tmp, "ws", "projects", "amp")
        self.assertTrue(os.path.isfile(os.path.join(local, "amp.kicad_pcb")))
        self.assertTrue(os.path.isfile(os.path.join(local, sync.MANIFEST)))
        self.assertIn("Heruntergeladen: 2", ui.shown[0][1])
        self.assertTrue(ui.shown[-1][1].startswith("Projekt amp.kicad_pro jetzt in KiCad öffnen?"))

        with open(os.path.join(local, "amp.kicad_pcb"), "wb") as f:
            f.write(b"(dummy v2)\n")
        ui = ScriptedUI(dirs=[local])
        app.action_push(ui)
        self.assertIn("Hochgeladen: 1", ui.shown[-1][1])
        self.assertEqual(self.dav.store.data(f"{P}/amp.kicad_pcb"), b"(dummy v2)\n")

        self.dav.store.put(f"{P}/amp.kicad_pcb", b"(dummy v3)\n")
        ui = ScriptedUI(dirs=[local])
        app.action_update(ui)
        self.assertIn("Heruntergeladen: 1", ui.shown[-1][1])

    def test_push_unconnected_folder_creates_remote_folder(self):
        local = os.path.join(self.tmp, "neu")
        os.makedirs(local)
        with open(os.path.join(local, "neu.kicad_pro"), "wb") as f:
            f.write(b"{}\n")
        ui = ScriptedUI(picks=["projects/", "Hier anlegen"], yes=[True], dirs=[local])
        app.action_push(ui)
        self.assertEqual(self.dav.store.data("/dav/projects/neu/neu.kicad_pro"), b"{}\n")
        self.assertEqual(sync.load_manifest(local)["remote_path"], "/dav/projects/neu")

    def test_wrong_password_three_times_cancels(self):
        ui = ScriptedUI(password="falsch")
        with self.assertRaises(app.Cancelled):
            app.session(ui)
        self.assertEqual(sum(1 for k, _ in ui.shown if k == "error"), 3)

    def test_update_requires_manifest(self):
        ui = ScriptedUI(dirs=[self.tmp])
        app.action_update(ui)
        self.assertEqual(ui.shown[0][0], "error")
        self.assertEqual(self.dav.log, [])

    def test_folder_of_other_server_is_refused(self):
        local = os.path.join(self.tmp, "x")
        os.makedirs(local)
        sync.save_manifest(local, {"server": "https://other.example.org", "remote_path": P, "files": {}})
        ui = ScriptedUI(dirs=[local])
        app.action_push(ui)
        self.assertEqual(ui.shown[-1][0], "error")
        self.assertEqual(self.dav.requests("PUT"), [])

    def test_settings_refuse_plain_http_to_network_host(self):
        calls = []

        class FormUI(ScriptedUI):
            def edit_settings(self, s, keyring_ok):
                calls.append(1)
                if len(calls) == 1:
                    return config.Settings("http://elager.example.org", "anna")
                return None

        ui = FormUI()
        self.assertIsNone(app.edit_settings(ui))
        self.assertEqual(len(calls), 2)
        self.assertIn("https://", ui.shown[0][1])
        self.assertEqual(config.load_settings().server_url, self.dav.url)  # unchanged


    # ------------------------------------------------------------ M3: local target stays in the workspace

    def test_m3_browse_drops_unsafe_names(self):
        class StubClient:
            def list_dir(self, cur):
                return [Entry(cur + "/ok", True), Entry(cur + "/../../x", True), Entry(cur + "/a\\b", True),
                        Entry(cur + "/CON", True), Entry("/elsewhere/y", True), Entry(cur + "/a/b", True)]

        names = [e.path for e in app._children(StubClient(), "/dav/projects")]
        self.assertEqual(names, ["/dav/projects/ok"])
        with self.assertRaises(ValueError):
            app.default_local_folder(config.load_settings(), "/dav/projects/../../.config/autostart")

    def test_m3_pull_refuses_target_outside_workspace(self):
        outside = os.path.join(self.tmp, "outside")
        os.makedirs(outside)
        ws = os.path.join(self.tmp, "ws")
        os.makedirs(ws)
        os.symlink(outside, os.path.join(ws, "projects"))  # workspace/projects leads elsewhere
        ui = ScriptedUI(picks=["projects/", "amp/", "Dieses Projekt holen", ws])
        app.action_pull(ui)
        self.assertEqual(ui.shown[-1][0], "error")
        self.assertEqual(os.listdir(outside), [])
        self.assertTrue(app.inside(os.path.join(ws, "a", "b"), ws))
        self.assertFalse(app.inside(os.path.join(ws, "projects", "amp"), ws))

    # ------------------------------------------------------------ M5: board open in KiCad

    def _synced_with_board(self):
        local = os.path.join(self.tmp, "ws", "projects", "amp")
        app.action_pull(ScriptedUI(picks=["projects/", "amp/", "Dieses Projekt holen", os.path.join(self.tmp, "ws")]))
        self.dav.store.put(f"{P}/amp.kicad_pcb", b"(board by bob)\n")
        return local, FakeBoard(local)

    def test_m5_unsaved_board_is_not_replaced(self):
        local, board = self._synced_with_board()
        ui = ScriptedUI(yes=[False])  # do not save the board
        with mock.patch.object(app, "_local_project", return_value=(local, board)):
            app.action_update(ui)
        with open(os.path.join(local, "amp.kicad_pcb"), "rb") as f:
            self.assertEqual(f.read(), b"(dummy)\n")
        self.assertIn("in KiCad geöffnet", ui.shown[-1][1])
        self.assertEqual(board.reverted, 0)

    def test_m5_saved_and_reloaded_board_is_replaced(self):
        local, board = self._synced_with_board()
        ui = ScriptedUI(yes=[True, True])  # save, then replace and reload
        with mock.patch.object(app, "_local_project", return_value=(local, board)):
            app.action_update(ui)
        with open(os.path.join(local, "amp.kicad_pcb"), "rb") as f:
            self.assertEqual(f.read(), b"(board by bob)\n")
        self.assertEqual((board.saved, board.reverted), (1, 1))

    def test_m5_failed_reload_puts_old_board_back(self):
        local, board = self._synced_with_board()
        board.revert_fails = True
        ui = ScriptedUI(yes=[True, True])
        with mock.patch.object(app, "_local_project", return_value=(local, board)):
            app.action_update(ui)
        with open(os.path.join(local, "amp.kicad_pcb"), "rb") as f:
            self.assertEqual(f.read(), b"(dummy)\n")
        self.assertIn("ACHTUNG", ui.shown[-1][1])
        copies = [n for n in os.listdir(local) if ".server-" in n]
        self.assertEqual(len(copies), 1)
        # the old state saved again is not pushed over bob's version while the copy lies there
        with open(os.path.join(local, "amp.kicad_pcb"), "wb") as f:
            f.write(b"(old state, Ctrl+S)\n")
        app.action_push(ScriptedUI(dirs=[local]))
        self.assertEqual(self.dav.store.data(f"{P}/amp.kicad_pcb"), b"(board by bob)\n")

    def test_m5_open_schematics_are_protected(self):
        local, board = self._synced_with_board()
        with open(os.path.join(local, "amp.kicad_sch"), "wb") as f:
            f.write(b"(sch)\n")
        ui = ScriptedUI(yes=[True, True, True])  # save, reload board, schematic editor is open
        self.assertEqual(app.open_files_to_protect(ui, local, board, saved=True), {"amp.kicad_sch"})
        ui = ScriptedUI(yes=[False, False])  # not reloadable, schematic editor closed
        self.assertEqual(app.open_files_to_protect(ui, local, board, saved=True), {"amp.kicad_pcb"})


class FakeBoard:
    """Stands in for kipy's Board: name, get_project().path, save(), revert()."""

    name = "amp.kicad_pcb"

    def __init__(self, folder):
        self.folder = folder
        self.saved = 0
        self.reverted = 0
        self.revert_fails = False

    def get_project(self):
        return mock.Mock(path=self.folder)

    def save(self):
        self.saved += 1

    def revert(self):
        if self.revert_fails:
            raise RuntimeError("revert failed")
        self.reverted += 1


if __name__ == "__main__":
    unittest.main()
