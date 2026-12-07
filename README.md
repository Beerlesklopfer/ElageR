# ElageR

Plattformunabhängige Elektronik-Lagerverwaltung, **drop-in kompatibel zu EleLa** (MMVisual), mit moderner Web-Oberfläche und **KI-Schnittstelle (MCP)**.

ElageR arbeitet direkt auf einer bestehenden EleLa-Datenbank (SQLite, PostgreSQL, MySQL/MariaDB). EleLa kann parallel weiterlaufen: Tabellen, Spalten, IDs, `IDGUID`/`IDGUIDT`/`AendDatum` und Lagerbuchungen werden so geschrieben, wie EleLa sie erwartet.

Ein einzelnes Programm (`elager`) enthält Datenbank-Kern, REST-API, Web-GUI und MCP-Server.

## Schnellstart

```sh
# neben der EleLa.ini starten – Verbindung wird aus der INI übernommen
elager                      # läuft im Hintergrund, GUI auf http://127.0.0.1:8484, öffnet den Browser
elager -f                   # im Vordergrund (Strg+C beendet)

# oder mit expliziter Datenbank
elager --db sqlite:///pfad/EleLa.sq3
elager --db 'postgres://user:pass@host/EleLa'

# neue, leere EleLa-kompatible Datenbank
elager new-db Lager.sq3

# laufende Instanzen anzeigen
elager status
```

Wichtige Optionen von `elager serve`:

| Option | Bedeutung |
|---|---|
| `-f`, `--foreground` | im Vordergrund bleiben; ohne diese Option startet `serve` im Hintergrund, meldet PID und Logdatei und kehrt zurück |
| `--log DATEI` | Logdatei des Hintergrundbetriebs (Standard: Linux `~/.local/state/elager/elager.log`, macOS `~/Library/Logs/ElageR/elager.log`, Windows `%LOCALAPPDATA%\ElageR\elager.log`; daneben `elager.pid`) |
| `-m`, `--mcp` | MCP über stdin/stdout (wie `elager mcp`): reicht an die laufende Instanz der Datenbank weiter und startet sie bei Bedarf im Hintergrund |
| `--config DATEI` | eigene Einstellungsdatei `ElageR.ini` (Standard: neben dem Programm, falls vorhanden, sonst Linux `~/.config/elager/ElageR.ini`, macOS `~/Library/Application Support/ElageR/ElageR.ini`, Windows `%APPDATA%\ElageR\ElageR.ini`) |
| `--bind 0.0.0.0:8484` | im Netz erreichbar machen (dann unbedingt `--token` setzen) |
| `--token GEHEIM` | Bearer-Token für `/api` und `/mcp` |
| `--user NAME` | Standard-Benutzername für Buchungen (sonst OS-Benutzer) |
| `--readonly` | Datenbank nur lesen |
| `--ai-readonly` | KI darf nur lesen |
| `--ai-user NAME` | Benutzername für KI-Änderungen (Standard `KI-Agent`) |
| `--doc-root DIR` | Verzeichnis, aus dem Projektunterlagen, PDFs, KiCad-/Gerber-Dateien und Datenblätter ausgeliefert werden dürfen (mehrfach möglich; ohne Angabe kein Dateizugriff) |
| `--path-map VON=NACH` | EleLa-Pfade übersetzen, z. B. `'\\PDC\Users=/mnt/pdc'` oder `H:=/mnt/h` (mehrfach möglich; ist das Projektverzeichnis in EleLa leer: `'($P)=/srv/projekte'`) |

**Hintergrundbetrieb:** `elager serve` startet sich selbst losgelöst vom Terminal neu (Linux/macOS: eigene Sitzung, Windows: ohne Konsole) und wartet, bis der Server antwortet. Schlägt der Start fehl, zeigt es das Ende der Logdatei. Beenden mit `kill <PID>` bzw. `taskkill /F /PID <PID>`. Für systemd (`Type=simple`) oder zur Fehlersuche `-f` verwenden. `elager mcp`, `db` und `new-db` laufen immer im Vordergrund.

**Eine Instanz je Datenbank und je Port:** Jeder ElageR-Prozess meldet sich über einen lokalen IPC-Kanal an (Linux/macOS: Unix-Socket `$XDG_RUNTIME_DIR/elager/db-<hash>.sock` bzw. `port-<port>.sock`, ohne `XDG_RUNTIME_DIR` unter `/run/user/<uid>/elager` oder `~/.local/state/elager/run`, macOS `~/Library/Application Support/ElageR/run`; Windows: Named Pipe `\\.\pipe\elager-db-<hash>`). Ein zweites `elager serve` für dieselbe Datenbank oder denselben Port bricht mit PID, Adresse und Datenbank der laufenden Instanz ab (ohne `--no-browser` öffnet es deren Oberfläche). `elager db install`/`uninstall` verlangen, dass die Instanz vorher beendet wird. `elager status` listet die laufenden Instanzen.

Fremde Webseiten haben keinen Zugriff: `/api` und `/mcp` lehnen Anfragen mit fremdem `Origin` ab; bei Bindung an `127.0.0.1` werden nur Loopback-Hostnamen (`localhost`, `127.x.x.x`, `[::1]`) akzeptiert. Ein Reverse-Proxy vor einem Loopback-gebundenen ElageR muss daher den Host nicht durchreichen (bei nginx kein `proxy_set_header Host $host`).

## Oberfläche

Übersicht, Bauteile (Typbaum, Varianten, Lagerplätze, Lieferanten, Bewegungen, Verwendung, Änderungsprotokoll), Lager (Kisten mit Fächer-Raster), Bestellungen (nach Lieferant gruppiert, Einlagern mit VPE und gewichtetem Einkaufspreis), Projekte (Stückliste, Verfügbarkeitsprüfung, Produktion buchen, Fehlteile bestellen, Stückliste direkt aus dem KiCad-Schaltplan oder per BOM-Export, Dokumente, Bilder, Projektordner mit PDF-/KiCad-/Gerber-Filter und ZIP-Download), Adressen, Gehäuse, Wissen.

Sprachen: Englisch (Standard), Deutsch, Französisch, Spanisch, Portugiesisch.

## KI-Schnittstelle (MCP)

ElageR spricht das Model Context Protocol – 31 Werkzeuge zum Suchen, Prüfen und (wenn erlaubt) Buchen und Bestellen. Änderungen der KI werden unter eigenem Benutzernamen protokolliert.

**Netzwerk (Streamable HTTP):** `http://<host>:8484/mcp`

```sh
claude mcp add --transport http elager http://127.0.0.1:8484/mcp
```

**Lokal (stdio)**, z. B. Claude Code oder Claude Desktop. `-m`/`--mcp` öffnet die Datenbank nicht selbst, sondern reicht stdin/stdout an die laufende ElageR-Instanz dieser Datenbank weiter (IPC). Läuft keine, startet es `elager serve` im Hintergrund (ohne Browser, mit denselben Optionen) und verbindet sich dann; die Instanz läuft danach weiter. `--ai-readonly` am Client schränkt nur dessen Sitzung ein. (`ELAGER_MCP_STANDALONE=1` stellt das alte Verhalten mit eigener Datenbankverbindung her – nur für Tests.)

```sh
claude mcp add --scope user elager -- /usr/bin/elager --mcp --ini /pfad/EleLa.ini
```

```json
{ "mcpServers": { "elager": { "command": "/usr/bin/elager", "args": ["--mcp", "--ini", "/pfad/EleLa.ini"] } } }
```

## Datenbank-Erweiterung (optional)

```sh
elager db info        # Verbindung, EleLa-Version, Erweiterung
elager db ddl         # DDL anzeigen
elager db install     # Trigger für Zeitstempel/Benutzer + Audit-Tabelle elager_audit
elager db uninstall [--purge]
```

Die Trigger stempeln `AendDatum`/`IDGUID`/`IDGUIDT` auch bei Änderungen durch EleLa oder andere Programme und schreiben ein Änderungsprotokoll mit Benutzer. Die EleLa-Tabellen selbst werden nicht verändert.

## Bauen und installieren

`deploy.sh` (bash) und `deploy.fish` (fish) tun dasselbe: Oberfläche bauen (`npm ci`, `npm run build`), Programm bauen (`cargo build --release`), Pakete nach `dist/` legen und nach `/usr/bin/elager` installieren (fragt nach dem sudo-Passwort).

```sh
./deploy.sh                    # bauen, Pakete erzeugen, mit sudo install nach /usr/bin/elager
./deploy.sh --no-install       # nur bauen und Pakete erzeugen
./deploy.sh --install-only     # nicht bauen, vorhandenes target/release/elager installieren
./deploy.sh --deb              # über das Debian-Paket installieren (sudo dpkg -i)
fish deploy.fish --no-install  # dasselbe mit fish
```

In `dist/` entstehen `elager-<version>-linux-x86_64.tar.gz` (Programm, README, LICENSE, Changelog, Handbuchseiten aus `man/`), `elager_<version>_amd64.deb` (nur wenn `dpkg-deb` vorhanden ist; `/usr/bin/elager`, Handbuchseiten unter `/usr/share/man`) und `SHA256SUMS`. Ohne `--deb` werden die Handbuchseiten ebenfalls nach `/usr/share/man` installiert. Ein laufender Hintergrund-Server wird nicht angehalten: ihn danach selbst neu starten (PID mit `ss -ltnp | grep elager` oder aus `~/.local/state/elager/elager.pid`). Der in Claude Code eingetragene MCP-Server nutzt `/usr/bin/elager`.

## Entwicklung

```sh
cd frontend && npm install && npm run build   # GUI nach frontend/dist
cargo build --release                          # bettet frontend/dist ein
cd frontend && npm run dev                     # GUI-Entwicklung, Proxy auf :8484
```

### Einstellungen

Unter **Einstellungen** lassen sich beide INI-Dateien bearbeiten:

- **EleLa.ini** – die Datei, mit der ElageR läuft (dieselbe, die EleLa liest). Alle in der EleLa-Hilfe dokumentierten Parameter erscheinen als Formularfelder, unbekannte Einträge als einfache Zeilen. Kommentare, Reihenfolge, Zeichensatz (UTF-8/ANSI) und Zeilenenden bleiben erhalten, die vorige Fassung liegt als `EleLa.ini.bak` daneben. „Verbindung testen“ prüft die Datenbankangaben, ohne zu speichern.
- **ElageR.ini** – eigene Einstellungen: Pfad zur EleLa.ini, Server (Adresse, Benutzer, Token, Nur-Lesen), freigegebene Dokumentordner, Pfadübersetzung und die Zugangsdaten der Distributoren. Kommandozeile und Umgebungsvariablen haben Vorrang; Änderungen wirken nach einem Neustart. Die Datei wird nur für das eigene Benutzerkonto lesbar angelegt.

Passwörter, Token und API-Schlüssel werden nie an den Browser geschickt, nur ersetzt oder entfernt. Jedes Verzeichnis- und Dateifeld hat einen Auswahlknopf, der die Ordner des Rechners zeigt, auf dem ElageR läuft. Mit `--readonly` beim Start sind die Einstellungen nur lesbar; `Readonly=1` in der ElageR.ini schützt nur die Datenbank, damit es sich auf der Einstellungsseite wieder abschalten lässt.

Einzelheiten:

- `--doc-root` bzw. `--path-map` auf der Kommandozeile ersetzen die Listen `DocRoot`/`PathMap` der ElageR.ini vollständig (keine Zusammenführung).
- ElageR.ini und Log beachten `$XDG_CONFIG_HOME` bzw. `$XDG_STATE_HOME`. Ist nur die Datei, nicht ihr Ordner beschreibbar, liegt die Sicherung unter `~/.local/state/elager/backup/` (unabhängig von `--log`).
- Server- und KI-Optionen (`--bind`, `--token`, `--user`, `--ai-user`, `--ai-readonly`, `--no-browser`) und ihre Umgebungsvariablen gelten auch ohne Unterbefehl, also für `elager` und `elager --mcp`.

Datenmodell: [docs/DATENMODELL.md](docs/DATENMODELL.md) · Distributor-APIs: [docs/LIEFERANTEN-APIS.md](docs/LIEFERANTEN-APIS.md) · Offene Punkte: [BACKLOG.md](BACKLOG.md) · Änderungen: [Changelog.md](Changelog.md)

**Nie gegen die Produktivdatenbank entwickeln** – immer auf einer Kopie testen.

## Lizenz

ElageR steht unter der [GNU Affero General Public License v3.0](LICENSE) (AGPL-3.0-only). KiCad-Dateien werden mit `konnect-sexp` aus [Konnect](https://github.com/mixelpixx/Konnect) gelesen (ebenfalls AGPL-3.0). Wer ElageR verändert und Anderen über ein Netzwerk zur Verfügung stellt, muss ihnen den Quelltext anbieten.
