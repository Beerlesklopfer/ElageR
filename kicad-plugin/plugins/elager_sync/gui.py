# SPDX-FileCopyrightText: 2026 ElageR contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Dialogs with whatever toolkit the plugin's Python has.

KiCad runs IPC plugins in a venv (created with --system-site-packages) of
KiCad's own Python on Windows/macOS and of the first python3 on PATH on
Linux. No GUI toolkit is guaranteed there, so the backends are tried in
this order:

1. wxPython – part of KiCad's bundled Python on Windows and macOS, on Linux
   only if the distribution's python3-wxgtk4.0 is installed;
2. tkinter – part of python.org builds, on Linux the package python3-tk;
3. zenity – present on most GNOME/GTK Linux desktops;
4. console – when started from a terminal (``python -m elager_sync``);
5. none – messages go to stderr (KiCad 10.0.1+ shows them in the status bar).

``ELAGER_KICAD_UI=wx|tk|zenity|console`` forces one backend.
"""

from __future__ import annotations

import contextlib
import os
import shutil
import subprocess
import sys
from typing import Iterator, List, Optional

from .config import Settings, default_workspace

TITLE = "ElageR"


class UI:
    """Base class: the generic parts built from the primitives."""

    name = "base"

    def info(self, text: str, title: str = TITLE) -> None:
        raise NotImplementedError

    def error(self, text: str, title: str = TITLE) -> None:
        self.info(text, title)

    def ask_yes_no(self, text: str, title: str = TITLE, default: bool = True) -> bool:
        raise NotImplementedError

    def ask_text(self, prompt: str, title: str = TITLE, default: str = "", secret: bool = False) -> Optional[str]:
        raise NotImplementedError

    def choose(self, prompt: str, items: List[str], title: str = TITLE) -> Optional[int]:
        raise NotImplementedError

    def choose_dir(self, prompt: str, initial: str = "") -> Optional[str]:
        return self.ask_text(prompt, default=initial)

    def choose_file(self, prompt: str, initial: str = "") -> Optional[str]:
        return self.ask_text(prompt, default=initial)

    def show_report(self, text: str, title: str = TITLE) -> None:
        self.info(text, title)

    @contextlib.contextmanager
    def busy(self, text: str) -> Iterator[None]:
        yield

    def edit_settings(self, s: Settings, keyring_ok: bool) -> Optional[Settings]:
        """Step by step; toolkits with real forms override this."""
        url = self.ask_text("Adresse des ElageR-Servers (https://…):", default=s.server_url)
        if url is None:
            return None
        user = self.ask_text("Benutzername in ElageR:", default=s.username)
        if user is None:
            return None
        ws = s.workspace or default_workspace()
        if self.ask_yes_no(f"Arbeitsordner für geholte Projekte:\n{ws}\n\nAnderen Ordner wählen?", default=False):
            chosen = self.choose_dir("Arbeitsordner wählen", ws)
            if chosen:
                ws = chosen
        ca = s.ca_file
        if self.ask_yes_no(
            "Eigene Zertifizierungsstelle (CA-Datei, PEM) für den Server verwenden?"
            + (f"\nAktuell: {ca}" if ca else ""),
            default=bool(ca),
        ):
            chosen = self.choose_file("CA-Datei (PEM) wählen", ca)
            ca = chosen or ca
        else:
            ca = ""
        verify = self.ask_yes_no("TLS-Zertifikat des Servers prüfen? (dringend empfohlen)", default=s.verify_tls)
        prl = self.ask_yes_no(
            "Auch die lokalen Projekteinstellungen (*.kicad_prl: offene Lagen, Ansicht) abgleichen?", default=s.sync_prl
        )
        remember = False
        if keyring_ok:
            remember = self.ask_yes_no(
                "Passwort im Schlüsselbund des Betriebssystems speichern?", default=s.remember_password
            )
        return Settings(url.strip(), user.strip(), ws, ca, verify, prl, remember)


# ---------------------------------------------------------------- wxPython


class WxUI(UI):
    name = "wx"

    def __init__(self) -> None:
        import wx  # type: ignore

        self.wx = wx
        self.app = wx.App(False)

    def info(self, text: str, title: str = TITLE) -> None:
        self.wx.MessageBox(text, title, self.wx.OK | self.wx.ICON_INFORMATION)

    def error(self, text: str, title: str = TITLE) -> None:
        self.wx.MessageBox(text, title, self.wx.OK | self.wx.ICON_ERROR)

    def ask_yes_no(self, text: str, title: str = TITLE, default: bool = True) -> bool:
        wx = self.wx
        style = wx.YES_NO | wx.ICON_QUESTION | (0 if default else wx.NO_DEFAULT)
        return wx.MessageBox(text, title, style) == wx.YES

    def ask_text(self, prompt: str, title: str = TITLE, default: str = "", secret: bool = False) -> Optional[str]:
        wx = self.wx
        if secret:
            dlg = wx.PasswordEntryDialog(None, prompt, title, default)
        else:
            dlg = wx.TextEntryDialog(None, prompt, title, default)
        try:
            return dlg.GetValue() if dlg.ShowModal() == wx.ID_OK else None
        finally:
            dlg.Destroy()

    def choose(self, prompt: str, items: List[str], title: str = TITLE) -> Optional[int]:
        wx = self.wx
        dlg = wx.SingleChoiceDialog(None, prompt, title, items)
        dlg.SetSize((560, 460))
        try:
            return dlg.GetSelection() if dlg.ShowModal() == wx.ID_OK else None
        finally:
            dlg.Destroy()

    def choose_dir(self, prompt: str, initial: str = "") -> Optional[str]:
        wx = self.wx
        dlg = wx.DirDialog(None, prompt, initial or os.path.expanduser("~"))
        try:
            return dlg.GetPath() if dlg.ShowModal() == wx.ID_OK else None
        finally:
            dlg.Destroy()

    def choose_file(self, prompt: str, initial: str = "") -> Optional[str]:
        wx = self.wx
        dlg = wx.FileDialog(None, prompt, os.path.dirname(initial) if initial else "", os.path.basename(initial),
                            "PEM (*.pem;*.crt)|*.pem;*.crt|Alle Dateien|*", wx.FD_OPEN | wx.FD_FILE_MUST_EXIST)
        try:
            return dlg.GetPath() if dlg.ShowModal() == wx.ID_OK else None
        finally:
            dlg.Destroy()

    def show_report(self, text: str, title: str = TITLE) -> None:
        wx = self.wx
        dlg = wx.Dialog(None, title=title, size=(640, 480), style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)
        box = wx.BoxSizer(wx.VERTICAL)
        tc = wx.TextCtrl(dlg, value=text, style=wx.TE_MULTILINE | wx.TE_READONLY | wx.HSCROLL)
        box.Add(tc, 1, wx.EXPAND | wx.ALL, 8)
        box.Add(dlg.CreateButtonSizer(wx.OK), 0, wx.EXPAND | wx.ALL, 8)
        dlg.SetSizer(box)
        dlg.ShowModal()
        dlg.Destroy()

    @contextlib.contextmanager
    def busy(self, text: str) -> Iterator[None]:
        info = self.wx.BusyInfo(text)
        try:
            yield
        finally:
            del info

    def edit_settings(self, s: Settings, keyring_ok: bool) -> Optional[Settings]:
        wx = self.wx
        dlg = wx.Dialog(None, title="ElageR – Einstellungen", style=wx.DEFAULT_DIALOG_STYLE | wx.RESIZE_BORDER)
        grid = wx.FlexGridSizer(0, 3, 6, 6)
        grid.AddGrowableCol(1, 1)

        def row(label: str, value: str, pick=None):
            grid.Add(wx.StaticText(dlg, label=label), 0, wx.ALIGN_CENTER_VERTICAL)
            tc = wx.TextCtrl(dlg, value=value, size=(380, -1))
            grid.Add(tc, 1, wx.EXPAND)
            if pick:
                b = wx.Button(dlg, label="…", style=wx.BU_EXACTFIT)
                b.Bind(wx.EVT_BUTTON, lambda _e: (lambda p: p and tc.SetValue(p))(pick(tc.GetValue())))
                grid.Add(b)
            else:
                grid.Add((0, 0))
            return tc

        url = row("Server-Adresse:", s.server_url)
        user = row("Benutzername:", s.username)
        ws = row("Arbeitsordner:", s.workspace or default_workspace(), lambda v: self.choose_dir("Arbeitsordner wählen", v))
        ca = row("CA-Datei (optional):", s.ca_file, lambda v: self.choose_file("CA-Datei (PEM) wählen", v))
        verify = wx.CheckBox(dlg, label="TLS-Zertifikat prüfen (empfohlen)")
        verify.SetValue(s.verify_tls)
        prl = wx.CheckBox(dlg, label="Auch *.kicad_prl abgleichen (lokale Ansicht)")
        prl.SetValue(s.sync_prl)
        remember = wx.CheckBox(dlg, label="Passwort im Schlüsselbund speichern")
        remember.SetValue(s.remember_password and keyring_ok)
        remember.Enable(keyring_ok)
        box = wx.BoxSizer(wx.VERTICAL)
        box.Add(grid, 0, wx.EXPAND | wx.ALL, 10)
        for cb in (verify, prl, remember):
            box.Add(cb, 0, wx.LEFT | wx.RIGHT | wx.BOTTOM, 10)
        if not keyring_ok:
            box.Add(wx.StaticText(dlg, label="Kein Schlüsselbund verfügbar: das Passwort wird bei jeder Aktion abgefragt."),
                    0, wx.LEFT | wx.RIGHT | wx.BOTTOM, 10)
        box.Add(dlg.CreateButtonSizer(wx.OK | wx.CANCEL), 0, wx.EXPAND | wx.ALL, 10)
        dlg.SetSizerAndFit(box)
        try:
            if dlg.ShowModal() != wx.ID_OK:
                return None
            return Settings(url.GetValue().strip(), user.GetValue().strip(), ws.GetValue().strip(),
                            ca.GetValue().strip(), verify.GetValue(), prl.GetValue(),
                            remember.GetValue() and keyring_ok)
        finally:
            dlg.Destroy()


# ---------------------------------------------------------------- tkinter


class TkUI(UI):
    name = "tk"

    def __init__(self) -> None:
        import tkinter as tk  # type: ignore
        from tkinter import filedialog, messagebox, simpledialog  # type: ignore

        self.tk = tk
        self.messagebox = messagebox
        self.simpledialog = simpledialog
        self.filedialog = filedialog
        self.root = tk.Tk()
        self.root.withdraw()

    def info(self, text: str, title: str = TITLE) -> None:
        self.messagebox.showinfo(title, text, parent=self.root)

    def error(self, text: str, title: str = TITLE) -> None:
        self.messagebox.showerror(title, text, parent=self.root)

    def ask_yes_no(self, text: str, title: str = TITLE, default: bool = True) -> bool:
        return bool(self.messagebox.askyesno(title, text, default="yes" if default else "no", parent=self.root))

    def ask_text(self, prompt: str, title: str = TITLE, default: str = "", secret: bool = False) -> Optional[str]:
        return self.simpledialog.askstring(title, prompt, initialvalue=default, show="•" if secret else None,
                                           parent=self.root)

    def _dialog(self, title: str):
        top = self.tk.Toplevel(self.root)
        top.title(title)
        top.transient(self.root)
        return top

    def choose(self, prompt: str, items: List[str], title: str = TITLE) -> Optional[int]:
        tk = self.tk
        top = self._dialog(title)
        result: List[Optional[int]] = [None]
        tk.Label(top, text=prompt, justify="left").pack(anchor="w", padx=10, pady=(10, 4))
        frame = tk.Frame(top)
        frame.pack(fill="both", expand=True, padx=10)
        lb = tk.Listbox(frame, width=70, height=min(max(len(items), 6), 20), activestyle="dotbox")
        sb = tk.Scrollbar(frame, command=lb.yview)
        lb.configure(yscrollcommand=sb.set)
        lb.pack(side="left", fill="both", expand=True)
        sb.pack(side="right", fill="y")
        for it in items:
            lb.insert("end", it)
        if items:
            lb.selection_set(0)

        def ok(_e=None):
            sel = lb.curselection()
            result[0] = sel[0] if sel else None
            top.destroy()

        lb.bind("<Double-Button-1>", ok)
        lb.bind("<Return>", ok)
        btns = tk.Frame(top)
        btns.pack(fill="x", padx=10, pady=10)
        tk.Button(btns, text="Abbrechen", command=top.destroy).pack(side="right")
        tk.Button(btns, text="OK", command=ok, default="active").pack(side="right", padx=6)
        top.bind("<Escape>", lambda _e: top.destroy())
        lb.focus_set()
        top.grab_set()
        self.root.wait_window(top)
        return result[0]

    def choose_dir(self, prompt: str, initial: str = "") -> Optional[str]:
        p = self.filedialog.askdirectory(title=prompt, initialdir=initial or os.path.expanduser("~"), parent=self.root)
        return p or None

    def choose_file(self, prompt: str, initial: str = "") -> Optional[str]:
        p = self.filedialog.askopenfilename(title=prompt, initialdir=os.path.dirname(initial) if initial else None,
                                            filetypes=[("PEM", "*.pem *.crt"), ("Alle Dateien", "*")], parent=self.root)
        return p or None

    def show_report(self, text: str, title: str = TITLE) -> None:
        tk = self.tk
        top = self._dialog(title)
        txt = tk.Text(top, width=90, height=min(max(text.count("\n") + 2, 8), 30), wrap="word")
        txt.insert("1.0", text)
        txt.configure(state="disabled")
        txt.pack(fill="both", expand=True, padx=10, pady=10)
        tk.Button(top, text="OK", command=top.destroy).pack(pady=(0, 10))
        top.grab_set()
        self.root.wait_window(top)

    def edit_settings(self, s: Settings, keyring_ok: bool) -> Optional[Settings]:
        tk = self.tk
        top = self._dialog("ElageR – Einstellungen")
        result: List[Optional[Settings]] = [None]
        vars_ = {}

        def row(r: int, label: str, key: str, value: str, pick=None):
            tk.Label(top, text=label).grid(row=r, column=0, sticky="w", padx=10, pady=4)
            v = tk.StringVar(value=value)
            tk.Entry(top, textvariable=v, width=50).grid(row=r, column=1, sticky="ew", pady=4)
            if pick:
                tk.Button(top, text="…", command=lambda: (lambda p: p and v.set(p))(pick(v.get()))).grid(
                    row=r, column=2, padx=(4, 10))
            vars_[key] = v

        row(0, "Server-Adresse:", "url", s.server_url)
        row(1, "Benutzername:", "user", s.username)
        row(2, "Arbeitsordner:", "ws", s.workspace or default_workspace(),
            lambda v: self.choose_dir("Arbeitsordner wählen", v))
        row(3, "CA-Datei (optional):", "ca", s.ca_file, lambda v: self.choose_file("CA-Datei (PEM) wählen", v))
        verify = tk.BooleanVar(value=s.verify_tls)
        prl = tk.BooleanVar(value=s.sync_prl)
        remember = tk.BooleanVar(value=s.remember_password and keyring_ok)
        tk.Checkbutton(top, text="TLS-Zertifikat prüfen (empfohlen)", variable=verify).grid(
            row=4, column=0, columnspan=3, sticky="w", padx=10)
        tk.Checkbutton(top, text="Auch *.kicad_prl abgleichen (lokale Ansicht)", variable=prl).grid(
            row=5, column=0, columnspan=3, sticky="w", padx=10)
        cb = tk.Checkbutton(top, text="Passwort im Schlüsselbund speichern", variable=remember)
        cb.grid(row=6, column=0, columnspan=3, sticky="w", padx=10)
        if not keyring_ok:
            cb.configure(state="disabled")

        def ok():
            result[0] = Settings(vars_["url"].get().strip(), vars_["user"].get().strip(), vars_["ws"].get().strip(),
                                 vars_["ca"].get().strip(), verify.get(), prl.get(), remember.get() and keyring_ok)
            top.destroy()

        btns = tk.Frame(top)
        btns.grid(row=7, column=0, columnspan=3, sticky="e", padx=10, pady=10)
        tk.Button(btns, text="OK", command=ok).pack(side="left", padx=6)
        tk.Button(btns, text="Abbrechen", command=top.destroy).pack(side="left")
        top.columnconfigure(1, weight=1)
        top.grab_set()
        self.root.wait_window(top)
        return result[0]


# ---------------------------------------------------------------- zenity


def _markup_escape(text: str) -> str:
    """zenity renders --text of lists and entries as Pango markup (no --no-markup there)."""
    return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


class ZenityUI(UI):
    name = "zenity"

    def __init__(self) -> None:
        self.exe = shutil.which("zenity")
        if not self.exe:
            raise RuntimeError("zenity fehlt")

    def _run(self, *args: str) -> "subprocess.CompletedProcess[str]":
        return subprocess.run([self.exe, *args], capture_output=True, text=True)

    def info(self, text: str, title: str = TITLE) -> None:
        self._run("--info", "--no-markup", "--title=" + title, "--text=" + text)

    def error(self, text: str, title: str = TITLE) -> None:
        self._run("--error", "--no-markup", "--title=" + title, "--text=" + text)

    def ask_yes_no(self, text: str, title: str = TITLE, default: bool = True) -> bool:
        args = ["--question", "--no-markup", "--title=" + title, "--text=" + text, "--ok-label", "Ja", "--cancel-label", "Nein"]
        if not default:
            args.append("--default-cancel")
        return self._run(*args).returncode == 0

    def ask_text(self, prompt: str, title: str = TITLE, default: str = "", secret: bool = False) -> Optional[str]:
        args = ["--entry", "--title=" + title, "--text=" + _markup_escape(prompt)]
        if secret:
            args.append("--hide-text")
        else:
            args.append("--entry-text=" + default)
        r = self._run(*args)
        return r.stdout.rstrip("\n") if r.returncode == 0 else None

    def choose(self, prompt: str, items: List[str], title: str = TITLE) -> Optional[int]:
        args = ["--list", "--title=" + title, "--text=" + _markup_escape(prompt), "--column", "Nr", "--column", "Eintrag",
                "--hide-column", "1", "--print-column", "1", "--width", "640", "--height", "460", "--"]
        # after "--" a server-supplied name like "--help" stays a list item, not an option
        for i, it in enumerate(items):
            args += [str(i), it]
        r = self._run(*args)
        out = r.stdout.strip().split("|")[0]
        return int(out) if r.returncode == 0 and out.isdigit() else None

    def choose_dir(self, prompt: str, initial: str = "") -> Optional[str]:
        args = ["--file-selection", "--directory", "--title=" + prompt]
        if initial:
            args.append("--filename=" + initial.rstrip("/") + "/")
        r = self._run(*args)
        return r.stdout.rstrip("\n") if r.returncode == 0 else None

    def choose_file(self, prompt: str, initial: str = "") -> Optional[str]:
        args = ["--file-selection", "--title=" + prompt]
        if initial:
            args.append("--filename=" + initial)
        r = self._run(*args)
        return r.stdout.rstrip("\n") if r.returncode == 0 else None

    def show_report(self, text: str, title: str = TITLE) -> None:
        subprocess.run([self.exe, "--text-info", "--title=" + title, "--width", "640", "--height", "480"],
                       input=text, text=True, capture_output=True)


# ---------------------------------------------------------------- console


class ConsoleUI(UI):
    name = "console"

    def info(self, text: str, title: str = TITLE) -> None:
        print(f"\n[{title}]\n{text}\n")

    def error(self, text: str, title: str = TITLE) -> None:
        print(f"\n[{title}] FEHLER\n{text}\n", file=sys.stderr)

    def ask_yes_no(self, text: str, title: str = TITLE, default: bool = True) -> bool:
        hint = "[J/n]" if default else "[j/N]"
        try:
            ans = input(f"{text} {hint} ").strip().lower()
        except EOFError:
            return default
        return default if not ans else ans in ("j", "ja", "y", "yes")

    def ask_text(self, prompt: str, title: str = TITLE, default: str = "", secret: bool = False) -> Optional[str]:
        try:
            if secret:
                import getpass

                return getpass.getpass(prompt + " ")
            ans = input(f"{prompt} [{default}] " if default else f"{prompt} ")
        except EOFError:
            return None
        return ans.strip() or default

    def choose(self, prompt: str, items: List[str], title: str = TITLE) -> Optional[int]:
        print(prompt)
        for i, it in enumerate(items, 1):
            print(f"  {i:3d}  {it}")
        try:
            ans = input("Nummer (leer = Abbruch): ").strip()
        except EOFError:
            return None
        return int(ans) - 1 if ans.isdigit() and 1 <= int(ans) <= len(items) else None


class NullUI(UI):
    """No toolkit and no terminal: report on stderr, decline every question."""

    name = "none"

    def info(self, text: str, title: str = TITLE) -> None:
        print(f"{title}: {text}", file=sys.stderr)

    def ask_yes_no(self, text: str, title: str = TITLE, default: bool = True) -> bool:
        return False

    def ask_text(self, prompt: str, title: str = TITLE, default: str = "", secret: bool = False) -> Optional[str]:
        return None

    def choose(self, prompt: str, items: List[str], title: str = TITLE) -> Optional[int]:
        return None


NO_TOOLKIT = (
    "Für die Dialoge des ElageR-Plugins fehlt ein GUI-Toolkit (wxPython, tkinter oder zenity). "
    "Unter Linux z. B. „sudo apt install python3-tk“ oder „zenity“ installieren und in KiCad unter "
    "Einstellungen → Plugins die Plugin-Umgebung neu erstellen."
)


def select_ui(prefer_console: bool = False) -> UI:
    forced = os.environ.get("ELAGER_KICAD_UI", "").strip().lower()
    order = ["wx", "tk", "zenity", "console"]
    if prefer_console:
        order = ["console"]
    if forced:
        order = [forced]
    graphical = sys.platform in ("win32", "darwin") or bool(
        os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")
    )
    for name in order:
        try:
            if name == "wx" and graphical:
                return WxUI()
            if name == "tk" and graphical:
                return TkUI()
            if name == "zenity" and graphical and not sys.platform.startswith(("win", "darwin")):
                return ZenityUI()
            if name == "console" and sys.stdin is not None and sys.stdin.isatty():
                return ConsoleUI()
        except Exception:  # noqa: BLE001 – toolkit missing or no display: try the next one
            continue
    ui = NullUI()
    ui.info(NO_TOOLKIT)
    return ui
