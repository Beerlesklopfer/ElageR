# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""The four actions: settings, pull ("Aus ElageR holen"), push ("Nach ElageR speichern"), update."""

from __future__ import annotations

import os
import sys
import traceback
from typing import List, Optional, Set, Tuple

from . import __version__, config, kicad_link, sync
from .davclient import AuthError, DavClient, DavError, InsecureUrlError, check_server_url
from .gui import UI, select_ui

DAV_ROOT = "/dav"


class Cancelled(Exception):
    pass


# ---------------------------------------------------------------- settings & login


def edit_settings(ui: UI, s: Optional[config.Settings] = None) -> Optional[config.Settings]:
    s = s or config.load_settings()
    keyring_ok = config.keyring_available()
    while True:
        new = ui.edit_settings(s, keyring_ok)
        if new is None:
            return None
        try:
            check_server_url(new.server_url)
        except InsecureUrlError as e:
            ui.error(str(e))
            s = new
            continue
        if new.ca_file and not os.path.isfile(os.path.expanduser(new.ca_file)):
            ui.error(f"Die CA-Datei {new.ca_file} gibt es nicht.")
            s = new
            continue
        break
    if not new.verify_tls:
        ui.info("Achtung: Ohne Prüfung des TLS-Zertifikats kann sich ein anderer Rechner als Server ausgeben "
                "und das Passwort mitlesen. Besser die CA-Datei des Servers angeben.")
    if not new.remember_password:
        config.forget_password(new)
    config.save_settings(new)
    return new


def login(ui: UI, s: config.Settings) -> DavClient:
    """Client with a checked password (keyring, else asked; up to three tries)."""
    scheme, host, port, _ = check_server_url(s.server_url)
    ca = os.path.expanduser(s.ca_file) if s.ca_file else ""
    if not s.username:
        client = DavClient(s.server_url, ca_file=ca, verify_tls=s.verify_tls)
        client.propfind(DAV_ROOT + "/", 0)
        return client
    password = config.stored_password(s)
    from_keyring = password is not None
    for _ in range(3):
        if password is None:
            password = ui.ask_text(f"Passwort für „{s.username}“ bei {host}:", secret=True)
            if password is None:
                raise Cancelled()
        client = DavClient(s.server_url, s.username, password, ca_file=ca, verify_tls=s.verify_tls)
        try:
            client.propfind(DAV_ROOT + "/", 0)
        except AuthError:
            client.close()
            ui.error("Anmeldung abgelehnt – Benutzername oder Passwort falsch.")
            if from_keyring:
                config.forget_password(s)
                from_keyring = False
            password = None
            continue
        if s.remember_password and not from_keyring:
            config.store_password(s, password)
        return client
    raise Cancelled()


def session(ui: UI) -> Tuple[config.Settings, DavClient]:
    s = config.load_settings()
    if not s.server_url:
        ui.info("Zuerst den ElageR-Server einrichten.")
        s = edit_settings(ui, s)
        if s is None:
            raise Cancelled()
    return s, login(ui, s)


# ---------------------------------------------------------------- remote browser


def _name(e) -> str:
    return e.path.rsplit("/", 1)[-1]


def _children(client: DavClient, cur: str) -> list:
    """Direct children of cur whose names are safe as local folder/file names.

    Names come from the server's hrefs: an encoded `/`, `..` or `\\` must not
    lead the local target out of the workspace.
    """
    out = []
    for e in client.list_dir(cur):
        if not e.path.startswith(cur + "/"):
            continue
        name = e.path[len(cur) + 1:]
        if sync.safe_segment(name):
            out.append(e)
    return out


def inside(path: str, base: str) -> bool:
    """path (after resolving symlinks and ..) lies in base or is base."""
    p = os.path.realpath(path)
    b = os.path.realpath(base)
    try:
        return os.path.commonpath([p, b]) == b
    except ValueError:  # other drive on Windows
        return False


def browse(ui: UI, client: DavClient, sync_prl: bool, pick_project: bool) -> Optional[Tuple[str, List[str]]]:
    """Walk /dav/ with PROPFIND Depth 1. Returns (remote folder, its *.kicad_pro names).

    pick_project: only folders with a *.kicad_pro can be taken; else any folder
    below a root (the parent for a new project).
    """
    cur = DAV_ROOT
    while True:
        entries = _children(client, cur)
        dirs = sorted((e for e in entries if e.is_dir and not sync.is_skipped(_name(e), True)),
                      key=lambda e: e.path.lower())
        pros = sorted(_name(e) for e in entries if not e.is_dir and e.path.endswith(".kicad_pro"))
        items: List[str] = []
        actions: List[Tuple[str, str]] = []
        if cur != DAV_ROOT:
            items.append(".. (eine Ebene zurück)")
            actions.append(("up", ""))
        if pick_project and pros:
            items.append(f"» Dieses Projekt holen: {', '.join(pros)}")
            actions.append(("take", ""))
        if not pick_project and cur != DAV_ROOT:
            items.append("» Hier anlegen")
            actions.append(("take", ""))
        for e in dirs:
            items.append(_name(e) + "/")
            actions.append(("into", e.path))
        if not items:
            ui.error(f"{cur}/ ist leer oder nicht lesbar.")
            return None
        where = cur + "/"
        prompt = (f"Projektordner auf dem Server wählen (Ordner mit *.kicad_pro).\nOrt: {where}"
                  if pick_project else f"Ordner auf dem Server wählen, in dem das Projekt angelegt wird.\nOrt: {where}")
        i = ui.choose(prompt, items, "ElageR – Server durchsuchen")
        if i is None:
            return None
        kind, path = actions[i]
        if kind == "up":
            cur = cur.rsplit("/", 1)[0] or DAV_ROOT
        elif kind == "into":
            cur = path
        else:
            return cur, pros


def default_local_folder(s: config.Settings, remote: str) -> str:
    rel = remote[len(DAV_ROOT):].strip("/")
    if not sync.safe_rel(rel):
        raise ValueError(f"Ungültiger Ordnername auf dem Server: {remote}")
    return os.path.join(s.workspace_dir(), *rel.split("/"))


# ---------------------------------------------------------------- actions


def action_settings(ui: UI) -> None:
    s = edit_settings(ui)
    if s is None:
        return
    if s.remember_password and s.username and config.stored_password(s) is None:
        pw = ui.ask_text(f"Passwort für „{s.username}“ jetzt im Schlüsselbund speichern (leer = später):", secret=True)
        if pw:
            config.store_password(s, pw)
    ui.info(f"Einstellungen gespeichert.\n{config.settings_path()}")


def action_pull(ui: UI, kicad=None) -> None:
    s, client = session(ui)
    try:
        picked = browse(ui, client, s.sync_prl, pick_project=True)
        if picked is None:
            return
        remote, pros = picked
        dest = default_local_folder(s, remote)
        base = s.workspace_dir()
        choice = ui.choose(f"Projekt {remote}/ holen nach:", [dest, "Anderen Ordner wählen …"], "ElageR – Ziel")
        if choice is None:
            return
        if choice == 1:
            parent = ui.choose_dir("Ordner wählen, in den das Projekt geholt wird", os.path.dirname(dest))
            if not parent:
                return
            dest = os.path.join(parent, remote.rsplit("/", 1)[-1])
            base = parent
        if not inside(dest, base) or os.path.realpath(dest) == os.path.realpath(base):
            ui.error(f"{dest} liegt nicht im Ordner {base} – abgebrochen.")
            return
        manifest = sync.load_manifest(dest) if os.path.isdir(dest) else None
        if manifest is not None:
            if manifest.get("remote_path") != remote:
                ui.error(f"{dest} ist schon mit {manifest.get('remote_url')} verbunden.")
                return
            if not ui.ask_yes_no(f"{dest} wurde schon geholt. Stattdessen vom Server aktualisieren?"):
                return
            _run_update(ui, client, s, dest, manifest, None)
            return
        with ui.busy("Lade das Projekt herunter …"):
            report = sync.pull(client, remote, dest, s.username, s.sync_prl)
        ui.show_report(report.summary(f"Aus ElageR geholt: {remote}/\nNach: {dest}"), "ElageR – Holen")
        pro = _project_file(dest, pros, ui)
        if pro and ui.ask_yes_no(f"Projekt {os.path.basename(pro)} jetzt in KiCad öffnen?"):
            if not kicad_link.open_project(pro, kicad):
                ui.error("KiCad wurde nicht gefunden. Bitte das Projekt von Hand öffnen:\n" + pro)
    finally:
        client.close()


def _project_file(folder: str, pros: List[str], ui: UI) -> Optional[str]:
    found = [p for p in pros if os.path.isfile(os.path.join(folder, p))]
    if not found:
        return None
    if len(found) == 1:
        return os.path.join(folder, found[0])
    i = ui.choose("Welches Projekt öffnen?", found)
    return os.path.join(folder, found[i]) if i is not None else None


def _local_project(ui: UI, kicad) -> Tuple[Optional[str], object]:
    """Folder of the project open in KiCad (via kipy), else asked."""
    board = kicad_link.open_board(kicad)
    folder, _ = kicad_link.project_of_board(board)
    if folder and os.path.isdir(folder):
        return folder, board
    folder = ui.choose_dir("Projektordner wählen", config.load_settings().workspace_dir())
    return folder, None


def _check_server(ui: UI, client: DavClient, manifest: dict) -> bool:
    if manifest.get("server") != client.url_of(""):
        ui.error(f"Dieser Ordner gehört zu {manifest.get('server')}, eingestellt ist {client.url_of('')}.\n"
                 "Bitte die Server-Adresse in den Einstellungen prüfen.")
        return False
    return True


def _offer_save(ui: UI, board, verb: str) -> bool:
    """True if the open board was saved (its file on disk is what KiCad shows)."""
    if board is not None and ui.ask_yes_no(f"Die Platine in KiCad vor dem {verb} speichern?\n"
                                           "(Den Schaltplan bitte selbst speichern.)"):
        if kicad_link.save_board(board):
            return True
        ui.error("Die Platine ließ sich nicht speichern.")
    return False


def action_push(ui: UI, kicad=None) -> None:
    folder, board = _local_project(ui, kicad)
    if not folder:
        return
    manifest = sync.load_manifest(folder)
    s, client = session(ui)
    try:
        if manifest is None:
            manifest = _connect_new(ui, client, s, folder)
            if manifest is None:
                return
        elif not _check_server(ui, client, manifest):
            return
        _offer_save(ui, board, "Hochladen")

        def confirm(files: List[str]) -> bool:
            return ui.ask_yes_no(
                "Diese Dateien wurden lokal gelöscht. Auch auf dem Server löschen?\n\n"
                + "\n".join(files[:30]) + ("\n…" if len(files) > 30 else ""),
                default=False,
            )

        with ui.busy("Gleiche mit ElageR ab …"):
            report = sync.push(client, folder, manifest, s.sync_prl, confirm)
        if report.conflicts:
            report.notes.append("Konflikt: Die Serverfassung liegt als *.server-<Zeit>.* daneben. Änderungen "
                                "zusammenführen, die Kopie löschen und erneut speichern – dann gilt die lokale Fassung.")
        ui.show_report(report.summary(f"Nach ElageR gespeichert: {manifest.get('remote_url')}"), "ElageR – Speichern")
    finally:
        client.close()


def _connect_new(ui: UI, client: DavClient, s: config.Settings, folder: str) -> Optional[dict]:
    """A local project not yet on the server: create its folder there."""
    if not ui.ask_yes_no(f"{folder} ist noch nicht mit ElageR verbunden.\nAuf dem Server einen Projektordner anlegen?"):
        return None
    picked = browse(ui, client, s.sync_prl, pick_project=False)
    if picked is None:
        return None
    parent, _ = picked
    name = os.path.basename(os.path.normpath(folder))
    name = ui.ask_text("Name des Ordners auf dem Server:", default=name)
    if not name or not sync.safe_segment(name) or sync.is_skipped(name, True):
        if name:
            ui.error(f"„{name}“ ist als Ordnername nicht erlaubt.")
        return None
    remote = f"{parent}/{name}"
    existing = client.stat(remote)
    if existing is not None:
        if client.list_dir(remote):
            ui.error(f"{remote}/ gibt es auf dem Server schon. Bitte „Aus ElageR holen“ verwenden "
                     "oder einen anderen Namen wählen.")
            return None
    else:
        client.mkcol(remote)
    return sync.new_manifest(client, remote, s.username)


def action_update(ui: UI, kicad=None) -> None:
    folder, board = _local_project(ui, kicad)
    if not folder:
        return
    manifest = sync.load_manifest(folder)
    if manifest is None:
        ui.error(f"{folder} ist nicht mit ElageR verbunden.\nZuerst „Aus ElageR holen“ oder „Nach ElageR speichern“.")
        return
    s, client = session(ui)
    try:
        if not _check_server(ui, client, manifest):
            return
        saved = _offer_save(ui, board, "Aktualisieren")
        protect = open_files_to_protect(ui, folder, board, saved)
        _run_update(ui, client, s, folder, manifest, board, protect)
    finally:
        client.close()


def open_files_to_protect(ui: UI, folder: str, board, saved: bool) -> Set[str]:
    """Files open in KiCad that an update must not replace (server version goes alongside).

    The board may be replaced only if it was just saved and the user agrees to
    reload it; otherwise a later Ctrl+S would write the old state back and the
    next push would upload it over the colleague's change.
    """
    protect: Set[str] = set()
    if board is None:
        return protect
    _, board_name = kicad_link.project_of_board(board)
    if board_name:
        if not saved or not ui.ask_yes_no(
            "Hat sich die Platine auf dem Server geändert: hier ersetzen und in KiCad neu laden?\n"
            "(Nein: Die Serverfassung kommt als *.server-<Zeit>.kicad_pcb daneben.)"
        ):
            protect.add(board_name)
    schematics = [r for r in sync.scan_local(folder) if r.endswith(".kicad_sch")]
    if schematics and ui.ask_yes_no(
        "Ist ein Schaltplan dieses Projekts im Schaltplan-Editor geöffnet?\n"
        "(Ja: Neue Schaltpläne vom Server kommen als Kopie daneben, statt die offenen Dateien zu ersetzen –\n"
        "sonst würde Strg+S dort die Serverfassung wieder überschreiben.)",
        default=True,
    ):
        protect.update(schematics)
    return protect


def _run_update(ui: UI, client: DavClient, s: config.Settings, folder: str, manifest: dict, board,
                protect: Optional[Set[str]] = None) -> None:
    protect = protect or set()
    _, board_name = kicad_link.project_of_board(board)
    before = None
    if board is not None and board_name and board_name not in protect:
        # kept to put back if KiCad cannot reload the board afterwards
        try:
            with open(os.path.join(folder, board_name), "rb") as f:
                before = (f.read(), dict(manifest["files"].get(board_name) or {}))
        except OSError:
            before = None

    def confirm(files: List[str]) -> bool:
        return ui.ask_yes_no(
            "Diese Dateien wurden auf dem Server gelöscht. Auch hier löschen?\n\n"
            + "\n".join(files[:30]) + ("\n…" if len(files) > 30 else ""),
            default=False,
        )

    with ui.busy("Hole Änderungen vom Server …"):
        report = sync.update(client, folder, manifest, s.sync_prl, confirm, protect)
    if report.conflicts:
        report.notes.append("Konflikt: Die lokale Datei blieb unverändert, die Serverfassung liegt als "
                            "*.server-<Zeit>.* daneben.")
    if any(r.endswith(".kicad_sch") for r in report.downloaded):
        report.notes.append("Schaltpläne wurden erneuert: Ist der Schaltplan-Editor offen, ihn OHNE Speichern "
                            "schließen und neu öffnen – sonst überschreibt Strg+S die neue Fassung.")
    if board is not None and board_name and board_name in report.downloaded:
        if not kicad_link.revert_board(board):
            copy = sync.undo_replace(folder, manifest, board_name, *before) if before else None
            report.notes.append(
                "ACHTUNG: KiCad konnte die Platine nicht neu laden. "
                + (f"Die lokale Platine ist wiederhergestellt, die Serverfassung liegt als {copy} daneben."
                   if copy else "Die Platine in KiCad OHNE Speichern schließen und neu öffnen.")
            )
    ui.show_report(report.summary(f"Vom Server aktualisiert: {manifest.get('remote_url')}"), "ElageR – Aktualisieren")


# ---------------------------------------------------------------- entry


ACTIONS = {
    "settings": lambda ui, k: action_settings(ui),
    "pull": action_pull,
    "push": action_push,
    "update": action_update,
}


def run(action: str, prefer_console: bool = False) -> int:
    ui = select_ui(prefer_console)
    kicad = kicad_link.connect()
    try:
        ACTIONS[action](ui, kicad)
        return 0
    except Cancelled:
        return 0
    except InsecureUrlError as e:
        ui.error(str(e))
    except AuthError as e:
        ui.error(e.message)
    except DavError as e:
        ui.error(f"Fehler bei der Verbindung mit ElageR:\n{e}")
    except (ValueError, OSError) as e:
        ui.error(str(e))
    except Exception as e:  # noqa: BLE001
        traceback.print_exc()
        ui.error(f"Unerwarteter Fehler im ElageR-Plugin {__version__}:\n{e!r}")
    return 1


def main(argv: Optional[List[str]] = None) -> int:
    import argparse

    ap = argparse.ArgumentParser(prog="elager_sync", description="KiCad-Projekte mit ElageR abgleichen (WebDAV)")
    ap.add_argument("action", choices=sorted(ACTIONS))
    ap.add_argument("--console", action="store_true", help="Fragen im Terminal statt in Dialogen")
    ap.add_argument("--version", action="version", version=__version__)
    a = ap.parse_args(argv)
    return run(a.action, a.console)


if __name__ == "__main__":
    sys.exit(main())
