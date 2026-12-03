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
```

Wichtige Optionen von `elager serve`:

| Option | Bedeutung |
|---|---|
| `-f`, `--foreground` | im Vordergrund bleiben; ohne diese Option startet `serve` im Hintergrund, meldet PID und Logdatei und kehrt zurück |
| `--log DATEI` | Logdatei des Hintergrundbetriebs (Standard: Linux `~/.local/state/elager/elager.log`, macOS `~/Library/Logs/ElageR/elager.log`, Windows `%LOCALAPPDATA%\ElageR\elager.log`; daneben `elager.pid`) |
| `--bind 0.0.0.0:8484` | im Netz erreichbar machen (dann unbedingt `--token` setzen) |
| `--token GEHEIM` | Bearer-Token für `/api` und `/mcp` |
| `--user NAME` | Standard-Benutzername für Buchungen (sonst OS-Benutzer) |
| `--readonly` | Datenbank nur lesen |
| `--ai-readonly` | KI darf nur lesen |
| `--ai-user NAME` | Benutzername für KI-Änderungen (Standard `KI-Agent`) |
| `--doc-root DIR` | Verzeichnis, aus dem Projektunterlagen, PDFs, KiCad-/Gerber-Dateien und Datenblätter ausgeliefert werden dürfen (mehrfach möglich; ohne Angabe kein Dateizugriff) |
| `--path-map VON=NACH` | EleLa-Pfade übersetzen, z. B. `'\\PDC\Users=/mnt/pdc'` oder `H:=/mnt/h` (mehrfach möglich; ist das Projektverzeichnis in EleLa leer: `'($P)=/srv/projekte'`) |

**Hintergrundbetrieb:** `elager serve` startet sich selbst losgelöst vom Terminal neu (Linux/macOS: eigene Sitzung, Windows: ohne Konsole) und wartet, bis der Server antwortet. Schlägt der Start fehl, zeigt es das Ende der Logdatei. Beenden mit `kill <PID>` bzw. `taskkill /F /PID <PID>`. Für systemd (`Type=simple`) oder zur Fehlersuche `-f` verwenden. `elager mcp`, `db` und `new-db` laufen immer im Vordergrund.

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

**Lokal (stdio)**, z. B. Claude Desktop:

```json
{ "mcpServers": { "elager": { "command": "elager", "args": ["--ini", "/pfad/EleLa.ini", "mcp"] } } }
```

## Datenbank-Erweiterung (optional)

```sh
elager db info        # Verbindung, EleLa-Version, Erweiterung
elager db ddl         # DDL anzeigen
elager db install     # Trigger für Zeitstempel/Benutzer + Audit-Tabelle elager_audit
elager db uninstall [--purge]
```

Die Trigger stempeln `AendDatum`/`IDGUID`/`IDGUIDT` auch bei Änderungen durch EleLa oder andere Programme und schreiben ein Änderungsprotokoll mit Benutzer. Die EleLa-Tabellen selbst werden nicht verändert.

## Entwicklung

```sh
cd frontend && npm install && npm run build   # GUI nach frontend/dist
cargo build --release                          # bettet frontend/dist ein
cd frontend && npm run dev                     # GUI-Entwicklung, Proxy auf :8484
```

Datenmodell: [docs/DATENMODELL.md](docs/DATENMODELL.md) · Distributor-APIs: [docs/LIEFERANTEN-APIS.md](docs/LIEFERANTEN-APIS.md) · Offene Punkte: [BACKLOG.md](BACKLOG.md) · Änderungen: [Changelog.md](Changelog.md)

**Nie gegen die Produktivdatenbank entwickeln** – immer auf einer Kopie testen.

## Lizenz

ElageR steht unter der [GNU Affero General Public License v3.0](LICENSE) (AGPL-3.0-only). KiCad-Dateien werden mit `konnect-sexp` aus [Konnect](https://github.com/mixelpixx/Konnect) gelesen (ebenfalls AGPL-3.0). Wer ElageR verändert und Anderen über ein Netzwerk zur Verfügung stellt, muss ihnen den Quelltext anbieten.
