# ElageR-Abgleich – KiCad-Plugin

Gleicht KiCad-Projektordner zwischen dem eigenen Rechner und dem ElageR-Server ab. ElageR stellt die Projektordner unter `/dav/` per WebDAV bereit (siehe Abschnitt „Projektordner über WebDAV (KiCad)“ im [Haupt-README](../README.md)); das Plugin holt ein Projekt in einen lokalen Arbeitsordner, lädt Änderungen wieder hoch und holt Änderungen anderer – ohne den Ordner als Netzlaufwerk einzubinden. KiCad arbeitet so immer auf lokalen Dateien, schnell und auch ohne Netz.

- **KiCad 9.0.1 und neuer, KiCad 10** – IPC-API-Plugin (kein altes SWIG-Plugin), installierbar über den Plugin- und Inhaltsmanager.
- **Knöpfe in der Leiste des Platineneditors (und des Schaltplan-Editors, sobald KiCad dort IPC-Plugins anbietet):** „Aus ElageR holen“, „Nach ElageR speichern“, „Vom Server aktualisieren“, „ElageR-Einstellungen“.
- **Ohne Fremdpakete:** HTTP, TLS und XML nur mit der Python-Standardbibliothek; einzige Abhängigkeit ist `kicad-python` (fragt KiCad nach dem offenen Projekt).

## Installieren

1. Paket bauen (oder fertig übernehmen): `sh kicad-plugin/build.sh` → `kicad-plugin/dist/elager-kicad-plugin-<Version>.zip`.
2. KiCad → **Plugin- und Inhaltsmanager** → **Aus Datei installieren …** → die ZIP-Datei wählen → **Änderungen anwenden**.
3. Beim ersten Start richtet KiCad für das Plugin eine eigene Python-Umgebung ein und installiert `kicad-python` (dauert einen Moment, braucht einmal Internet).
4. In **Einstellungen → Plugins** muss die **KiCad-API** eingeschaltet sein. Unter Linux nimmt KiCad das erste `python3` im Suchpfad, unter Windows und macOS sein eigenes Python.
5. Die vier Knöpfe erscheinen im **Platineneditor**. Fehlen sie: Einstellungen → Plugins prüfen; nach einem Python-Wechsel dort per Rechtsklick „Plugin-Umgebung neu erstellen“.

Ohne KiCad laufen die Aktionen auch im Terminal: `cd kicad-plugin/plugins && python3 -m elager_sync pull --console` (ebenso `push`, `update`, `settings`). Ohne KiCad fragt das Plugin bei `push`/`update` nach dem Projektordner.

### Dialoge (GUI-Toolkit)

KiCad legt für IPC-Plugins eine eigene Python-Umgebung an (venv mit `--system-site-packages`); ein GUI-Toolkit ist dort **nicht** garantiert. Das Plugin nimmt deshalb, was da ist:

| Reihenfolge | Toolkit | wo es typischerweise vorhanden ist |
|---|---|---|
| 1 | wxPython | im Python von KiCad unter Windows und macOS; unter Linux nur mit `python3-wxgtk4.0` |
| 2 | tkinter | python.org-Python; unter Linux Paket `python3-tk` |
| 3 | zenity | die meisten GNOME/GTK-Desktops unter Linux |
| 4 | Terminal | `python3 -m elager_sync … --console` |

Findet es keins, steht ein Hinweis in der Statuszeile von KiCad (ab 10.0.1) bzw. auf stderr. Unter Linux genügt meist `sudo apt install zenity` oder `python3-tk`. Mit `ELAGER_KICAD_UI=wx|tk|zenity|console` lässt sich eins erzwingen. wxPython wird bewusst **nicht** über `requirements.txt` nachinstalliert: KiCad installiert nur fertige Wheels (`--only-binary :all:`), und für Linux gibt es auf PyPI keine.

## Einrichten

Beim ersten Holen oder Speichern öffnet sich „ElageR-Einstellungen“:

- **Server-Adresse:** z. B. `https://elager.example.org`. Unverschlüsseltes `http://` nimmt das Plugin nur für diesen Rechner an (`localhost`, `127.0.0.1`, `::1`) – ElageR lehnt Benutzername und Passwort über http aus dem Netz ohnehin ab.
- **Benutzername:** der ElageR-Benutzer. Zum Speichern braucht er das Recht `projekte`, und der Ordner muss auf dem Server unter `[Dateien] DavSchreibbar` stehen; lesen darf jede Rolle.
- **Passwort:** wird bei jeder Aktion abgefragt. Nur wenn das Python-Paket `keyring` und ein Schlüsselbund des Betriebssystems vorhanden sind, kann es dort gespeichert werden (Häkchen „Passwort im Schlüsselbund speichern“) – **nie** in einer Datei.
- **Arbeitsordner:** wohin geholt wird, Vorgabe `~/ElageR-Projekte`; ein Projekt `/dav/projects/Verstärker/` landet in `~/ElageR-Projekte/projects/Verstärker/`. Mit „…“ wählbar.
- **CA-Datei:** PEM-Datei der eigenen Zertifizierungsstelle, wenn der Server ein Zertifikat aus dem Hausnetz hat. Das Zertifikat wird immer geprüft, außer man schaltet „TLS-Zertifikat prüfen“ bewusst ab (nicht empfohlen).
- **`*.kicad_prl` abgleichen:** Vorgabe aus – die Datei enthält nur die lokale Ansicht (sichtbare Lagen, Fenster) und würde bei jedem Öffnen zu Konflikten führen.

Die Einstellungen liegen in `~/.config/elager-kicad/settings.json` (Linux), `%APPDATA%\ElageR-KiCad\settings.json` (Windows) bzw. `~/Library/Application Support/ElageR-KiCad/settings.json` (macOS).

## Arbeitsweise

### Aus ElageR holen

Zeigt die freigegebenen Ordner des Servers (`/dav/` mit PROPFIND, Ebene für Ebene). Ein Ordner mit einer `*.kicad_pro` lässt sich mit „» Dieses Projekt holen“ wählen. Das Plugin lädt den Ordner samt Unterordnern Byte für Byte in den Arbeitsordner (der Zielordner muss leer sein und im Arbeitsordner bzw. im gewählten Ordner liegen – auch über Symlinks; Ordnernamen vom Server mit `/`, `\`, `..` oder unter Windows ungültigen Zeichen werden nicht angezeigt) und schreibt dort `.elager-sync.json`: Server-Adresse und je Datei ETag, Größe, Änderungszeit auf dem Server und SHA-256 beim Holen. Das Manifest wird gleich zu Beginn und laufend geschrieben: Bricht das Holen ab, holt „Vom Server aktualisieren“ den Rest. Danach bietet es an, das Projekt in KiCad zu öffnen.

### Nach ElageR speichern

Nimmt den Ordner des im Platineneditor offenen Projekts (über `kicad-python`: `board.get_project().path`). Vorher fragt es, ob die Platine gespeichert werden soll; den Schaltplan bitte selbst speichern (der Schaltplan-Editor hat in KiCad 9/10 keine Plugin-API). Dann vergleicht es jede Datei mit dem Stand in `.elager-sync.json` (SHA-256) und den Stand auf dem Server (ETags per PROPFIND):

- **lokal geändert, Server unverändert:** `PUT` mit `If-Match: <ETag>`.
- **lokal neu:** `PUT` mit `If-None-Match: *`; fehlende Ordner legt es mit `MKCOL` an.
- **lokal gelöscht:** Das Plugin listet die Dateien und fragt, ob sie auch auf dem Server gelöscht werden sollen (`DELETE` mit `If-Match`). Bei „Nein“ bleiben sie dort, „Vom Server aktualisieren“ holt sie zurück.
- **noch nicht verbunden:** Ein lokales Projekt ohne `.elager-sync.json` kann das Plugin auf dem Server neu anlegen (Ordner auf dem Server wählen, „» Hier anlegen“).

### Vom Server aktualisieren

Holt Änderungen in einen schon verbundenen Ordner: neue und auf dem Server geänderte Dateien werden geladen, wenn die lokale Datei seit dem letzten Abgleich unverändert ist. Auf dem Server gelöschte Dateien löscht es lokal nur nach Rückfrage.

Offene Dateien: Die im Platineneditor offene Platine wird nur ersetzt, wenn sie vorher gespeichert wurde und man zustimmt, sie danach neu zu laden. Sonst – oder wenn KiCad sie nicht neu laden kann – bleibt die lokale Platine, und die Serverfassung kommt als Konfliktkopie daneben; ein späteres Strg+S mit dem alten Stand kann so die Änderung der Kollegin nicht still überschreiben. Ebenso fragt das Plugin, ob ein Schaltplan im Schaltplan-Editor offen ist: Dann kommen neue Schaltpläne als Kopie daneben.

### Konflikte

Das Plugin überschreibt nie still eine Änderung – weder auf dem Server noch lokal:

- Wurde eine Datei **auf beiden Seiten** geändert (ETag auf dem Server weicht vom Stand in `.elager-sync.json` ab, oder der Server antwortet auf `If-Match` mit **412**), bleibt die Serverfassung auf dem Server und die lokale Datei unverändert. Die Serverfassung wird lokal **daneben** gespeichert: `platine.server-20261211-142233.kicad_pcb`.
- Solange die Kopie daneben liegt, lädt „Nach ElageR speichern“ diese Datei **nicht** hoch (Hinweis in der Übersicht). Änderungen zusammenführen (z. B. die Kopie in KiCad öffnen und vergleichen), die Kopie löschen und erneut „Nach ElageR speichern“ – dann ersetzt die lokale Fassung genau die gesehene Serverfassung. Ändert jemand die Datei in der Zwischenzeit noch einmal, gibt es wieder einen Konflikt.
- Sind beide Fassungen inhaltlich gleich, wird einfach übernommen.
- Konfliktkopien (`*.server-<Zeit>.*`) werden nie hochgeladen.

Nach jeder Aktion zeigt das Plugin eine Übersicht: heruntergeladen, hochgeladen, gelöscht, unverändert, übersprungen, Konflikte, vom Server abgelehnt, Hinweise.

### Was nie abgeglichen wird

Versteckte Dateien und Ordner (alles mit `.` am Anfang, z. B. `.git`, `.local`, `.elager-sync.json`), Sicherungsordner `*-backups/`, KiCad-Sperrdateien `~*.lck`, `fp-info-cache`, `_autosave-*`, `#auto_saved_files#`, `*.kicad_prl` (außer eingeschaltet), Konfliktkopien und eigene temporäre Dateien; Einstellungs-, Datenbank- und Schlüsseldateien (`*.ini`, `*.db`, `*.sq3`, `*.sqlite`, `*.env`, `*.pem`, `*.key` …), die ElageR ohnehin sperrt; Namen, die Windows nicht speichern kann (`? * < > | " :`, Punkt oder Leerzeichen am Ende, `CON`, `NUL`, `COM1` …). Namen, die sich auf dem Server nur in Groß-/Kleinschreibung oder Unicode-Form unterscheiden (`Lib/` und `lib/`), würden unter Windows und macOS zu einer Datei: Sie werden auf beiden Seiten übersprungen, mit Hinweis, sie auf dem Server umzubenennen. Dateien, die der Server ablehnt (**403**, z. B. Einstellungs- oder Datenbankdateien oder ein nur lesbarer Ordner), stehen in der Übersicht unter „Vom Server abgelehnt“; die übrigen Dateien werden trotzdem abgeglichen.

## Grenzen

- **Wo die Knöpfe erscheinen:** Alle Aktionen melden sich für den Platineneditor und den Schaltplan-Editor an (`"scopes": ["pcb", "schematic"]` in `plugin.json`). KiCad 9 und 10 zeigen IPC-Plugin-Knöpfe nur im Platineneditor, der Schaltplan-Editor folgt mit KiCad 11. Die Projektverwaltung (Hauptfenster) fragt in KiCad 10.0.6 Plugin-Aktionen überhaupt nicht ab; dort gibt es deshalb keine Knöpfe. Für ein Projekt ohne Platine: Platineneditor allein öffnen oder `python3 -m elager_sync …` im Terminal.
- **Schaltplan speichern/neu laden:** geht in KiCad 9/10 nicht über die API – vor dem Speichern selbst speichern, nach dem Aktualisieren selbst neu öffnen.
- **Kein Sperren:** Zwei Leute können dieselbe Datei gleichzeitig bearbeiten; das Plugin erkennt es beim Speichern (Konflikt), verhindert es aber nicht. KiCad-Projektdateien lassen sich nicht automatisch zusammenführen. Hat jemand das Projekt über das eingebundene Laufwerk in KiCad offen (Sperre durch die KiCad-Sperrdateien, ab ElageR mit Projektsperre), lehnt der Server Schreibzugriffe anderer mit 423 ab; das Plugin meldet diese Dateien dann als nicht hochgeladen.
- **Löschen von Ordnern:** Leere Ordner bleiben auf dem Server stehen, wenn ihre Dateien gelöscht werden.
- **Größe:** Dateien werden im Speicher gehalten; der Server nimmt bis 256 MiB je Datei an, größere Antworten lehnt das Plugin ab (Ordnerlisten bis 8 MiB). Für KiCad-Projekte reicht das.
- **Passwort:** ohne `keyring` bei jeder Aktion neu, denn jede Aktion ist ein eigener Prozess.
- **„In KiCad öffnen“** startet `kicad <Projekt>.kicad_pro` als neues Programm; der Pfad kommt von KiCad selbst, sonst aus dem Suchpfad bzw. den üblichen Installationsorten (`ELAGER_KICAD_EXE` überschreibt).

## Entwicklung

```sh
cd kicad-plugin
python3 -m unittest -v      # Tests gegen einen WebDAV-Testserver im Prozess (127.0.0.1, freier Port)
sh build.sh                 # dist/elager-kicad-plugin-<Version>.zip
python3 art/make_icons.py   # Symbole neu zeichnen (braucht Inkscape)
```

Die Version steht nur in `plugins/elager_sync/__init__.py` (`__version__`); `build.sh` schreibt sie in `metadata.json`. Aufbau des Pakets: `metadata.json` (PCM, `runtime: "ipc"`), `plugins/plugin.json` (IPC-Plugin mit vier Aktionen, je eine Python-Datei als Einstieg), `plugins/requirements.txt`, `plugins/elager_sync/` (Abgleich, WebDAV-Client, Dialoge), `plugins/icons/` (24 und 48 Pixel, hell/dunkel), `resources/icon.png` (64 Pixel für den Inhaltsmanager).
