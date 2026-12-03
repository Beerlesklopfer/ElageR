# Changelog

Alle relevanten Änderungen an ElageR. Jeder Pull Request ergänzt hier einen Eintrag (neueste oben).

## [Unreleased]

### 2026-12-03 – Preisstaffel korrigiert (PR `fix/preisstaffel`)

- „Ab Menge“ der Lieferantenangebote liegt in `bauteiladr.EPMenge`, nicht in `MengeEP` (belegt am EleLa-Lieferantenreiter und an den Demodaten). Bisher galten alle Staffelpreise schon ab 1 Stück, sodass Bestellungen den günstigsten Großmengenpreis bekamen.
- `EPreis` wird aus `EPreisM / MengeEP` berechnet; MCP-Werkzeug `add_supplier_offer` schreibt `from_quantity` nach `EPMenge`.
- Lieferanten-Dialog der GUI mit den EleLa-Feldern: E-Preis je Menge, Menge je E-Preis, E-Preis (VPE), Ab Menge, VPE, Stückelung, Rabatt.
- Datenmodell-Dokumentation entsprechend berichtigt; Unit-Tests für Staffel und Preisberechnung.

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
