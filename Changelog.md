# Changelog

Alle relevanten Änderungen an ElageR. Jeder Pull Request ergänzt hier einen Eintrag (neueste oben).

## [Unreleased]

### 2026-12-07 – Gleichzeitige Buchungen verlieren keine Menge mehr (PR `fix/buchung-mutex`)

- Fehler (PostgreSQL, MySQL/MariaDB): Zwei gleichzeitige Buchungen auf denselben Lagereintrag (zwei Browser, MCP und Web) lasen beide den alten Bestand und überschrieben sich; eine Buchung ging verloren, oder sie scheiterte an einer doppelten Journal-ID. Ein Wareneingang derselben Bestellposition konnte doppelt gebucht werden, eine Buchung per Variante zwei Lagereinträge anlegen. Unter SQLite war der Fehler nicht nachweisbar, weil Schreibtransaktionen schon mit `BEGIN IMMEDIATE` laufen.
- Die Datenbank sperrt jetzt selbst: Buchungstransaktionen lesen jede Zeile, die sie ändern, sperrend (PostgreSQL `FOR NO KEY UPDATE`, damit Fremdschlüssel-Prüfungen nicht blockieren; MySQL `FOR UPDATE`). Feste Reihenfolge: (MySQL: `param`) → Bestellposition → Bauteil → Varianten → Lagereinträge (je aufsteigend nach ID) → Zielkiste → ID-Sperren. Eine Buchung auf einen Lagereintrag sperrt erst dessen Variante. Umlagern und Produktion sperren alle beteiligten Varianten und Lagereinträge vorab; neue Lagereinträge entstehen nur unter der Sperre ihrer Variante. Bestandsprüfungen (Löschen, Produktion, Einkaufspreis) rechnen mit den gesperrten Zeilen. Das schützt gegen eine zweite ElageR-Instanz und andere Rechner sowie gegen Programme, die dieselben Zeilen ebenfalls sperren. Ob EleLa sperrt, ist ungeprüft.
- MySQL/MariaDB: Alle Schreibtransaktionen laufen mit READ COMMITTED statt REPEATABLE READ, damit sie nach dem Sperren den aktuellen Stand lesen; sonst konnte `MAX(ID)+1` nach einer vorherigen Lesung (Namensprüfung) einen veralteten Stand sehen und eine doppelte ID erzeugen. **Hinweis:** Bei eingeschaltetem Binärlog muss `binlog_format` auf ROW oder MIXED stehen (Standard bei MariaDB und MySQL ab 5.7.7); mit STATEMENT lehnt der Server jeden Schreibzugriff mit Fehler 1665 ab, ElageR meldet das dann mit diesem Hinweis. Gegen MySQL ist nichts getestet.
- Neue IDs ohne automatische ID-Vergabe (`MAX(ID)+1`): PostgreSQL serialisiert sie mit `pg_advisory_xact_lock` je Tabelle (in der Reihenfolge `bauteilvariante` → `bauteilkiste` → `bauteilbewegung`; Umlagern legt deshalb den Zielplatz vor der Entnahme an), MySQL mit einer Zeilensperre auf `param` (DB-Version), die mit Commit oder Rollback endet. Buchungen nehmen sie gleich nach `BEGIN` (vor allen Zeilensperren), damit sie nicht mit Stammdaten-Schreibern über Kreuz warten, die `param` erst beim Einfügen sperren. Fehlt die Zeile `ParNr = 1`, verweigert ElageR das Einfügen mit Meldung, statt ungeschützt eine ID zu vergeben. Beides serialisiert nur ElageR-Instanzen untereinander. SQLite bleibt unverändert.
- Zusätzlich reiht eine prozessinterne Sperre (Mutex, `Db::begin_stock`) die Buchungen einer Instanz nacheinander ein, statt sie auf Datenbanksperren warten zu lassen. Sie gilt für Buchen, Inventur, Umlagern, Wareneingang, Produktion, Neuanlage einer Variante mit Bestand sowie das Löschen von Bauteil und Variante. Eine Buchung ohne diese Sperre wird mit einem internen Fehler abgewiesen.
- Zeitgrenzen und Meldungen: Nach 30 s Warten auf die Sperre, bei Sperr-Timeout (15 s: PostgreSQL `lock_timeout`, MySQL `innodb_lock_wait_timeout`, SQLite Busy-Timeout) und bei Deadlock meldet ElageR „Lager ist gerade durch eine andere Buchung belegt – bitte erneut versuchen“ (HTTP 409). Nach einem Deadlock wird die Buchung vorher bis zu zweimal wiederholt.
- Wareneingang auf einen Lagereintrag einer anderen Variante wird abgewiesen.
- Löschen eines Bauteils sperrt zuerst das Bauteil, Neuanlage einer Variante ebenfalls: Eine gleichzeitig (in einem anderen Prozess) angelegte Variante blieb sonst ohne Bauteil zurück.
- Neue Lagereinträge (Buchung per Variante mit Kiste, Umlagern, Neuanlage einer Variante mit Kiste) prüfen, ob die Zielkiste existiert („Kiste #… nicht gefunden“), und halten sie bis zum Commit fest (PostgreSQL `FOR KEY SHARE`, MySQL `LOCK IN SHARE MODE`). Das Löschen der Kiste sperrt sie vor der Verweisprüfung exklusiv; diese Hälfte liegt in PR `feat/adressverwaltung`, das `generic_delete` umbaut.
- Lagereintrag bearbeiten (`PUT /api/stock/{id}`): Variante und Bauteil lassen sich nicht mehr ändern (das umging die Buchungssperre); eine neue Kiste muss existieren.
- Umlagern von einem Lagereintrag ohne Variante (Altdaten) meldet „Lagereintrag #… hat keine Variante“ statt dauerhaft „Lager ist gerade belegt“.
- Sperr-Timeout und Deadlock außerhalb von Buchungen (z. B. MySQL 1213/1205 beim Anlegen einer Bestellung oder beim Speichern von Stammdaten) melden REST und MCP als „Datensatz ist gerade durch eine andere Änderung gesperrt – bitte erneut versuchen“ (HTTP 409) statt mit dem rohen Datenbanktext.
- Tests (SQLite, optional PostgreSQL über `ELAGER_TEST_PG_URL`; je mit einer und zwei Datenbankverbindungen): parallele Buchungen auf einen und auf zwei Lagereinträge, Wareneingänge derselben Bestellposition, Buchungen per Variante ohne Lagereintrag, Umlagern in Gegenrichtung, Produktion gegen Umlagern, Löschen einer Variante gegen Buchungen, Umlagern mit neuem Ziel gegen Neuanlage per Variante, Löschen eines Bauteils gegen Neuanlage von Varianten (auf PostgreSQL mit zwei Verbindungen per Mutationsprobe geprüft: ohne Bauteilsperre bleiben verwaiste Varianten zurück). Dazu Abweisungen beim Bearbeiten von Lagereinträgen und bei fehlender Zielkiste. Auf PostgreSQL zusätzlich mit vorübergehend angelegten Fremdschlüsseln sowie Erkennung von Sperr-Timeout und Deadlock. Geprüft werden Endbestand, lückenloses Journal `bauteilbewegung`, genau ein Lagereintrag, keine doppelten IDs und kein Deadlock.

### 2026-12-03 – Deploy-Skripte (PR `feat/lieferanten-api`)

- `deploy.sh` (bash) und `deploy.fish` (fish): bauen Oberfläche und Programm, erzeugen in `dist/` ein `elager-<version>-linux-x86_64.tar.gz`, ein Debian-Paket `elager_<version>_amd64.deb` (mit `dpkg-deb`, sonst übersprungen) und `SHA256SUMS`, und installieren nach `/usr/bin/elager`.
- Optionen: `--no-install` (nur Pakete), `--install-only` (nicht bauen), `--deb` (Installation über `dpkg -i`), `-h`/`--help`.
- Handbuchseiten aus `man/` (sofern vorhanden) kommen ins tar.gz, ins Debian-Paket und bei direkter Installation nach `/usr/share/man`.
- Nach der Installation werden die Version und ein Hinweis zum Neustart einer laufenden Hintergrundinstanz ausgegeben; laufende Prozesse werden nicht beendet. `dist/` ist in `.gitignore`.

### 2026-12-03 – Einstellungen: EleLa.ini und ElageR.ini (PR `feat/lieferanten-api`)

- Neue Reiter unter Einstellungen zum Bearbeiten der **EleLa.ini** (alle Parameter der EleLa-Hilfe als Formular, unbekannte Einträge roh) und der neuen **ElageR.ini**. Die Dateien werden zeilengenau geändert: Kommentare, Reihenfolge, BOM, ANSI/UTF-8 und CRLF bleiben erhalten; vorher wird `.bak` angelegt. Hat EleLa oder ein Editor die Datei zwischenzeitlich geändert, wird nicht überschrieben.
- **ElageR.ini** (`--config`, `ELAGER_CONFIG`): Pfad zur EleLa.ini, Server-Einstellungen, Dokumentordner, Pfadübersetzung, Zugangsdaten für Mouser, DigiKey, Farnell, TME und LCSC. Kommandozeile und Umgebung haben Vorrang. Neue Datei nur für den Eigentümer lesbar (Unix 0600).
- Geheimnisse (DB-Passwort, Token, API-Schlüssel) verlassen den Server nie. „Verbindung testen“ benutzt das gespeicherte Passwort nur für den gespeicherten Server.
- Pfadauswahl für jedes Verzeichnis- und Dateifeld (Ordner des Servers, `/api/fs`).
- Doku der Distributor-Schnittstellen: `docs/LIEFERANTEN-APIS.md`.
- Nach Review: Wer Datenbanktyp, Server, Port oder Benutzer ändert, muss das Passwort neu eingeben (sonst ginge das gespeicherte an einen fremden Server). Geleerte Felder entfernen den Eintrag, damit EleLa seinen Standard nimmt. Bei doppelten Einträgen gilt wie in EleLa der erste.
- Schreiben mit `fsync`, ohne kurz lesbare Temp-Datei, mit Eigentümer/Gruppe des Originals und Sperre gegen gleichzeitiges Speichern. Ist nur die Datei, nicht ihr Ordner beschreibbar (z. B. `/opt/EleLa`), wird an Ort und Stelle geschrieben; die Sicherung liegt dann im ElageR-Statusordner.
- Dokumentordner liefern nie `*.ini` (auch `*.ini.bak`), Datenbankdateien (`*.sq3` …), `.env` oder `.pem` aus. Ordnerauswahl und Verbindungstest sind im Netzwerk ohne Token gesperrt.
- Pfadauswahl übersetzt für die EleLa.ini zurück in EleLa-Pfade (`/mnt/pdc/…` → `\\PDC\…`) und startet bei relativen Pfaden im EleLa-Verzeichnis. Relative Pfade in der ElageR.ini gelten ab deren Ordner.
- Reiterwechsel, Wechsel auf eine andere Seite (Menü, Links, Suche, Zurück) und Schließen der Seite fragen bei ungespeicherten Änderungen nach. `Readonly=1` in der ElageR.ini sperrt die Einstellungsseite nicht mehr (nur `--readonly`).
- Zweite Review-Runde: Der Passwortschutz prüft das Ergebnis aller Änderungen einer Anfrage. Eine fremde, geteilte EleLa.ini wird an Ort und Stelle geschrieben, damit Eigentümer und Gruppe bleiben. Einstellungen lesen und schreiben im Netzwerk nur mit Token. Die Dateisperre gilt nur für Dateien (Ordner wie `archiv.db` und Keynote-Dateien bleiben sichtbar); unter Windows sind versteckte, System- und `AppData`-Einträge gesperrt.
- Server- und KI-Optionen sind jetzt global: `ELAGER_TOKEN`, `ELAGER_BIND`, `ELAGER_USER` und `ELAGER_AI_USER` wirkten bei `elager` ohne Unterbefehl bisher nicht (Token stillschweigend ignoriert); `elager --mcp --ai-readonly` geht jetzt.
- Handbuchseiten `elager(1)` und `elager.ini(5)` auf Englisch, Deutsch, Französisch, Spanisch und Portugiesisch (`man/`).
- Neuer Schalter `-m`/`--mcp`: nur MCP über stdin/stdout, nie HTTP-Server oder Hintergrundbetrieb. Die KI-Einrichtung schlägt `… elager --mcp --ini …` vor und als Programm `/usr/bin/elager` statt eines Build-Verzeichnisses.

### 2026-12-03 – Hintergrundbetrieb, `-f/--foreground` (PR `feat/bom-abgleich-werte`)

- `elager serve` (auch der Start ohne Unterbefehl) läuft auf allen Plattformen im Hintergrund: startet sich losgelöst neu, wartet bis der Server antwortet und meldet PID, Adresse und Logdatei. Schlägt der Start fehl, erscheint das Ende des Logs im Terminal; ist der Port belegt, wird gar nicht erst gestartet.
- `-f`/`--foreground` bleibt im Vordergrund (systemd, Fehlersuche); `--log DATEI` wählt die Logdatei, daneben liegt `elager.pid`.
- Linux/macOS: sauberes Beenden auch per `SIGTERM` (`kill <PID>`); `elager.pid` wird beim Beenden entfernt. Antwortet der Server nicht, wird der Hintergrundprozess wieder beendet.

### 2026-12-03 – Stückliste: Abgleich nach Wert und Gehäuse (PR `feat/bom-abgleich-werte`)

- Werte werden als elektrische Größen verglichen: KiCad `33k`, `4k7`, `3p3`, `10 uF / 50V` finden EleLa-Bauteile wie `R 33 KOhm`, `R 4,7 KOhm`, `100nF`. Die Art (Ω/F/H) kommt aus Einheit, Bezeichner (R/C/L) oder Kategorie; ein 33-pF-Kondensator trifft also nie den 33-kΩ-Widerstand, Potis (RV) keine Widerstände.
- Gehäuse werden wortweise verglichen: `R_Axial_DIN0207_…` ↔ `0207`, `DIP-8_W7.62mm` ↔ `DIP 8`, `SOIC-8` ↔ `SO 08`, `TO-92_Wide` ↔ `TO-92`.
- Gibt es das Bauteil, aber nicht im passenden Gehäuse, wird das Bauteil zugeordnet und als „Wert (Gehäuse fehlt)“ markiert (in der Vorschau gelb). Bei mehreren Treffern gewinnt die Variante im passenden Gehäuse mit dem meisten Bestand; ohne passendes Gehäuse bleibt die Zeile bei mehreren Kandidaten lieber leer als falsch.
- Nie als Widerstand/Kondensator verwendet: Potis, Trimmer, NTC/PTC, Fotowiderstände, Shunts, Arrays (`RN`, `R_Array_…`). `M` ist Mega, `m` Milli (`4M7`, `10mH`), `MHz` ist kein Wert. Werte mit Zusatz (`100n 50V`, `4k7 5%`, `0R`) werden erkannt.
- Teilenummern werden auch gegen Variantennamen verglichen (`BC547B`).

## [0.1.0] – 2026-12-03

Erste Veröffentlichung. Programmdateien für Linux (x86_64) und Windows (x86_64); macOS folgt.

### 2026-12-03 – Release 0.1.0 (PR `release/v0.1.0`)

- Versionsstand 0.1.0 festgelegt, Changelog-Abschnitt für die Veröffentlichung.

### 2026-12-03 – SPDX-Kennungen (PR `feat/kicad-schaltplan-stueckliste`)

- Alle Quelldateien (Rust, Svelte, JavaScript, CSS, HTML, `Cargo.toml`) tragen einen SPDX-Kopf: `SPDX-FileCopyrightText: 2026 ElageR contributors` und `SPDX-License-Identifier: AGPL-3.0-only`.
- `REUSE.toml` versieht Dateien ohne Kommentarmöglichkeit (JSON, Lock-Dateien, Markdown, `.gitignore`, Bilder/Schriften) mit denselben Angaben.
- Lizenztext zusätzlich unter `LICENSES/AGPL-3.0-only.txt` (REUSE-Konvention); `LICENSE` bleibt unverändert.
- EleLa-Schema (`reference/elela_v4_schema_sqlite.sql`) als Fremdwerk von EleLa (MMVisual) unter AGPL-3.0-or-later ausgewiesen (`REUSE.toml`, `LICENSES/AGPL-3.0-or-later.txt`).

### 2026-12-03 – Stückliste direkt aus dem KiCad-Schaltplan (PR `feat/kicad-schaltplan-stueckliste`)

- Stücklisten-Import liest `.kicad_sch` (KiCad 6–10) direkt – kein CSV-Export aus KiCad mehr nötig. Quellen: Schaltplan im Projektordner (mit allen Unterplänen), hochgeladene Datei (nur Hauptplan) oder wie bisher CSV/TSV.
- Mehrteilige Bauteile (U1A/U1B) zählen einmal, mehrfach verwendete Unterpläne liefern je Instanz eine Position (R10, R20 …); Versorgungssymbole fallen weg; „nicht bestücken“ (DNP) und nicht annotierte Bauteile werden als Hinweis gemeldet, fehlende Unterpläne ebenso.
- Gleiche Bauteile werden zusammengefasst und einmal mit dem Lager abgeglichen; Positionen werden natürlich sortiert (C2 vor C10) – gilt auch für den CSV-Import.
- KI-Schnittstelle: `import_bom` nimmt alternativ `schematic` (Pfad, z. B. aus `project_files`).
- Referenzen werden wie in KiCad über den Blattpfad aufgelöst (KiCad 7+: `instances`, KiCad 6: `symbol_instances`) – unabhängig vom gespeicherten Projektnamen, auch bei umbenannten Dateien. Abgeglichen mit `kicad-cli` an acht echten Projekten: identische Bauteillisten.
- „Nicht bestücken“ / „nicht in Stückliste“ an einem Unterplan-Blatt gilt für alles darunter. Unterpläne werden neben dem verweisenden Blatt und im Projektordner gesucht, nur innerhalb der freigegebenen Ordner.
- Schutz gegen fehlerhafte oder böswillige Dateien: je Schaltplan max. 6 MB, zusammen max. 20 MB, Verschachtelungstiefe begrenzt, zyklische Unterpläne werden erkannt, höchstens zwei Importe gleichzeitig; Eingabefehler kommen als 400 statt 500 zurück.
- Gleiche Referenz mit unterschiedlichen Werten wird gemeldet. Bezeichner wie `SW1-4` bleiben beim Schaltplan-Import unverändert. Wird mehr als eine Quelle geschickt, lehnt der Server ab.
- Import-Dialog beginnt bei jedem Öffnen leer; eine hochgeladene Datei überschreibt nicht mehr den eingefügten CSV-Text.
- Lizenz: ElageR steht jetzt unter **AGPL-3.0-only** (vorher MIT), weil KiCad-Dateien mit `konnect-sexp` aus Konnect gelesen werden.

### 2026-12-03 – PostgreSQL: leere Felder; Bereich für `claude mcp add` (PR `feat/mcp-scope`)

- **Behoben:** Auf PostgreSQL schlug das Speichern fehl, wenn ein Zahlen-, Datums- oder Auswahlfeld leer war (z. B. „Neues Projekt“ ohne Kunde: `column "adr_id" is of type integer but expression is of type text`). Leere Werte werden jetzt mit dem Typ der Spalte als NULL übergeben.
- KI-Schnittstelle: Auswahl, wo Claude Code den Server einträgt – nur dieser Ordner (`--scope local`), benutzerweit (`user`) oder projektweit in `.mcp.json` (`project`; der Token steht dort als `${ELAGER_TOKEN}`, nicht im Klartext). Die Wahl wird im Browser gespeichert.
- BACKLOG #14: Projekt-Firmware (Ordner/Git-Repository).

### 2026-12-03 – Projektunterlagen: Dokumente, Bilder, Projektordner mit KiCad und Gerber (PR `feat/projektunterlagen`)

- Projektseite mit Reitern **Stückliste | Dokumente | Bilder | Projektordner**.
- Dokumente (`projektdoku`): Bezeichnung, Thema, Version/Revision, Bearbeiter, Datum, PDF und Dokument; anlegen, bearbeiten, löschen (wie EleLa mit `IDGUID`/`AendDatum`).
- Bilder: Projektbild und weitere Bilder des Projekts (`foto` mit `ID_ID` = Projektbild).
- Projektordner (`projekt.Handbuch`, `($P)` aus Parameter „VerzProjekt“): Ordner durchblättern, Filter **PDF / KiCad / Gerber / Bilder / 3D-CAD / Dokumente** (rekursiv), Ordner als ZIP herunterladen – Gerber-Ordner mit einem Klick für den Leiterplattenfertiger.
- Dateizugriff nur, wenn der Server mit `--doc-root DIR` gestartet wird; Windows-Pfade aus EleLa werden mit `--path-map VON=NACH` übersetzt (z. B. `\\PDC\Users=/mnt/pdc`). Pfade außerhalb der Freigaben – auch über `..` oder Symlinks – werden abgewiesen; HTML/SVG u. ä. nur als Download, damit keine Skripte im Ursprung der GUI laufen.
- Datenblatt- und Dokumentpfade (`DocLink`) öffnen sich direkt, sobald der Dateizugriff eingerichtet ist (BACKLOG #10).
- Bild- und Dateilinks tragen einen eigenen Nur-Lese-Schlüssel (bei jedem Start neu) statt des API-Tokens – Links im Browserverlauf erlauben keine Änderungen. Dateien werden gestreamt, höchstens zwei ZIPs gleichzeitig; versteckte Dateien (`.git`, `.ssh`, `.env` …) werden nie ausgeliefert; Symlink-Schleifen werden erkannt.
- Pfadzuordnung: Umlaute an der Präfixgrenze (z. B. `H:\Ändern`) führten zum Absturz – behoben; Präfixe gelten nur bis zur Ordnergrenze; ist `($P)` in EleLa leer, greift `--path-map "($P)=/srv/projekte"`.
- Gelöschte Projektdokumente werden wie in EleLa nur als `Geloescht` markiert.
- KI-Schnittstelle: `get_project` liefert Dokumente und Bilder mit; neue Werkzeuge `project_files` (Dateien im Projektordner nach Art) und `read_file` (Textinhalt, z. B. KiCad-Schaltplan oder Gerber, max. 512 KiB).

### 2026-12-03 – Schutz vor Zugriffen fremder Webseiten (PR `fix/cors`)

- Permissive CORS entfernt: Bisher konnte jede im Browser geöffnete Webseite über `localhost:8484` Daten lesen und Lager buchen. Die GUI kommt vom selben Ursprung und braucht kein CORS.
- Origin-/Host-Prüfung für `/api` und `/mcp` (MCP-Spezifikation): fremde `Origin` → 403; bei Bindung an Loopback zusätzlich nur Loopback-Hostnamen – echte IP-Adressen oder `localhost`, nicht etwa `127.evil.com` (schützt vor DNS-Rebinding). Werkzeuge ohne `Origin` (Claude Code, curl) und der Vite-Dev-Server funktionieren weiter.

### 2026-12-03 – Pfad zur EleLa.ini als lokale Einstellung (PR `feat/ini-pfad-einstellung`)

- Einstellungen: Feld „Pfad zur EleLa.ini“, im Browser gespeichert wie Name und Sprache; leer = die INI, mit der der Server läuft.
- `/api/info` liefert `ini_path` (absolut) und `exe_path`; die KI-Seite setzt beide in die stdio-Konfiguration für Claude Desktop und in einen neuen `claude mcp add … -- elager --ini … mcp`-Befehl ein (sicher gequotet: POSIX-Einfachanführung, Windows-Pfade in doppelten Anführungszeichen). Ist kein Pfad bekannt, weist die Seite auf die Einstellung hin.
- Zusätzlich lokal einstellbar: „Pfad zum Programm elager“, falls Browser und Server auf verschiedenen Rechnern laufen. Windows-Pfade erscheinen ohne `\\?\`-Präfix.

### 2026-12-03 – Bilder mit Vorschau beim Überfahren (PR `feat/bilder-vorschau`)

- Neue Komponente `Photo`: Miniaturbild; beim Überfahren mit der Maus oder Tastaturfokus größere Vorschau neben dem Bild, Klick öffnet das Bild groß. Bilder ohne gespeicherte Daten (nur Dateipfad) blenden sich aus.
- Bilder in Bauteilliste, Bauteildetail (Hauptbild plus Galerie aller Bauteil-, Varianten- und Gehäusebilder), Varianten- und Lagerplatztabelle, Kisteninhalt und Fächer-Raster, Bestellungen, Projekt-Stückliste, Gehäuse und Adressen. Reihenfolge: Bauteil, Variante, Gehäuse.
- API liefert dafür `bauteil_foto_id`, `variante_foto_id`, `gehause_foto_id`; Bilder werden 5 Minuten im Browser zwischengespeichert. Ist ein Bild nicht ladbar, wird das nächste (Variante, Gehäuse) versucht.
- Mit `--token` dürfen Bilder den Token als `?token=` tragen (nur `GET /api/photos/{id}`), da `<img>` keinen Header senden kann.

### 2026-12-03 – Abgleich mit der EleLa-Oberfläche (PR `feat/elela-abgleich`)

- Bauteil-`Info` (in EleLa die wichtigste Kurzbeschreibung, z. B. „SMD 0805 50V Keramik“) in Liste und Detail; Filter und globale Suche durchsuchen `Info` von Bauteil und Variante.
- Varianten ohne Bezeichnung werden wie in EleLa über ihr Gehäuse benannt; Varianten-Dialog um Artikel-Nr. 2 und Info ergänzt.
- Datenblätter (`Handbuch`) sind in EleLa meist Dateipfade (UNC, Laufwerk, SMB): Anzeige des Dateinamens mit „Pfad kopieren“, Link nur bei http(s).
- Lagerplatz-Dialog: Fachposition X/Y/Z, Bezeichnung und Barcode editierbar – damit füllt sich das Fächer-Raster auch ohne EleLa (Backlog #8).
- Unbekannte `/api/…`-Pfade liefern 404 als JSON statt der GUI-Seite.

### 2026-12-03 – Preisstaffel korrigiert (PR `fix/preisstaffel`)

- „Ab Menge“ der Lieferantenangebote liegt in `bauteiladr.EPMenge`, nicht in `MengeEP` (belegt am EleLa-Lieferantenreiter und an den Demodaten). Bisher galten alle Staffelpreise schon ab 1 Stück, sodass Bestellungen den günstigsten Großmengenpreis bekamen.
- `EPreis` wird aus `EPreisM / MengeEP` berechnet; MCP-Werkzeug `add_supplier_offer` schreibt `from_quantity` nach `EPMenge`.
- Lieferanten-Dialog der GUI mit den EleLa-Feldern: E-Preis je Menge, Menge je E-Preis, E-Preis (VPE), Ab Menge, VPE, Stückelung, Rabatt.
- Staffel zählt in Bestelleinheiten (VPE), wie `EPreis` und `bestellen.Menge`; Angebote verschiedener Lieferanten werden über den Stückpreis verglichen (bisher Preis je Packung). „Fehlteile bestellen“ wählt den Lieferanten über die Stückzahl und bestellt dessen Packungen.
- `EPreis` wird auch dann aus `EPreisM / MengeEP` berechnet, wenn die GUI ein leeres Preisfeld mitschickt oder nur einer der beiden Werte geändert wird (Rest aus dem gespeicherten Satz).
- Hinweis: Angebote, die mit früheren ElageR-Testständen über MCP `add_supplier_offer` angelegt wurden, tragen die Staffel in `MengeEP`. Produktivdaten sind nicht betroffen (ElageR war noch nicht im Einsatz).
- Datenmodell-Dokumentation entsprechend berichtigt; Unit-Tests für Staffel, VPE-Vergleich und Preisberechnung.

### 2026-12-03 – Web-Oberfläche (direkt committet, vor Einführung des PR-Workflows)

- Svelte-5-GUI, ins Programm eingebettet: Übersicht, Bauteile (Typbaum, Liste, Detail mit Varianten, Lagerplätzen, Lieferanten, Bewegungen, Verwendung, Änderungsprotokoll), Lager mit Fächer-Raster, Bestellungen nach Lieferant mit Einlagern, Projekte mit Verfügbarkeitsprüfung, Produktion, Fehlteilbestellung und KiCad-BOM-Import, Adressen/Gehäuse/Wissen, KI-Seite mit MCP-Konfiguration, Einstellungen.
- Lokalisierung EN (Standard), DE, FR, ES, PT.
- README für ElageR neu geschrieben.

### 2026-12-03 – Fundament (direkt committet, vor Einführung des PR-Workflows)

- Rust-Kern mit Datenbankschicht für SQLite, PostgreSQL und MySQL/MariaDB auf dem unveränderten EleLa-V4.2-Schema; Verbindung direkt aus `EleLa.ini` (Drop-in-Betrieb).
- EleLa-konforme Schreibweise: `IDGUID`, `IDGUIDT` (Delphi-TDateTime), `AendDatum`, Lagerjournal `bauteilbewegung` (PMMenge/Menge).
- Fachlogik: Bauteile/Varianten/Typbaum, Lagerbuchung, Inventur, Umlagerung, Bestellwesen inkl. Einlagern mit VPE und gewichtetem E-Preis, Projekte mit Bedarfsprüfung, Produktionsbuchung, Fehlteile bestellen, KiCad-BOM-Import, globale Suche.
- DDL-Erweiterung (`elager db install|uninstall|ddl`): Trigger für Zeitstempel/Benutzer und Audit-Tabelle `elager_audit`, additiv und entfernbar.
- REST-API für die GUI und KI-Schnittstelle (MCP) über HTTP (`/mcp`) und stdio (`elager mcp`) mit 29 Werkzeugen; KI-Buchungen laufen unter eigenem Benutzernamen, optional schreibgeschützt (`--ai-readonly`), optionaler Bearer-Token.
- Dokumentation des Datenmodells in `docs/DATENMODELL.md`, Backlog in `BACKLOG.md`.
