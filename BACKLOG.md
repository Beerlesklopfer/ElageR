# Backlog

Offene Arbeitspakete. Jedes Paket wird als eigener PR umgesetzt (inkl. Eintrag in `Changelog.md`).

| # | Thema | Beschreibung | Herkunft |
| --- | --- | --- | --- |
| 1 | Code-Konvention umsetzen | Bestandscode überarbeiten: Meldungen an Benutzer auf Deutsch, Kommentare sowie Variablen-, Funktions-, Struct- und API-Feldnamen auf Englisch. EleLa-Spaltennamen (`Bezeichnung`, `Menge` …) bleiben, da Schema. Betrifft v. a. `src/db/*`, `src/config.rs`, `src/domain/parts.rs`, `src/domain/stock.rs`, `src/domain/orders.rs`. | Vorgabe 03.12.2026 |
| 2 | Lieferantensuche inkl. AliExpress | Bauteilsuche bei Distributoren (DigiKey, Mouser, LCSC, Farnell/Nexar) und – sofern eine nutzbare API verfügbar ist – AliExpress. Treffer als Lieferanten-Angebot (`bauteiladr`) übernehmbar, auch über MCP. | Vorgabe 03.12.2026 |
| 3 | Lokalisierung GUI | Standard EN, zusätzlich DE/FR/ES/PT; Sprachumschalter, Übersetzungsdateien. | Vorgabe 03.12.2026 |
| 4 | Status-Codes verifizieren | `bestellen.Status` 6 (storniert), `bauteilkiste.Status` 1/4, `kiste.Status` 5–8 gegen produktive EleLa-Datenbank prüfen (nur lesend). | Datenmodell, offene Punkte |
| 5 | Weitere Datenbanken | MS SQL Server und Firebird anbinden (EleLa unterstützt beide). | Datenmodell |
| 6 | Etiketten/Barcodes | Etikettendruck mit QR-/Barcode für Kisten und Bauteile, 2D-Scan (EleLa-Steuercodes). | README |
| 7 | Positionen verknüpfen | In der Projekt-Stückliste eine Position per Suche mit einer Bauteilvariante verknüpfen (bisher nur per BOM-Import oder MCP). | GUI-Test |
| 9 | Lagerplatz-Status | Bedeutung der Statusbuchstaben F G L P N A M von `bauteilkiste.Status` (EleLa-Reiter Kiste/Lager) belegen und in der GUI anzeigen. | EleLa-Screenshots |
| 11 | Haltbarkeit | `bauteilkiste.Haltbar` anzeigen/pflegen; 30.12.1899 (Delphi-Null) als „kein Datum“ behandeln (EleLa zeigt dort „Restdauer −1545 Monate“). | EleLa-Screenshots |
| 12 | Projektversionen | Projektversionen und Filter „Nur aktuelle Projekte“ wie in EleLa. | EleLa-Screenshots |
| 13 | Netzbetrieb absichern | Bei `--bind 0.0.0.0` ohne `--token` schützt nur der Vergleich Origin = Host; eine Rebinding-Domain erfüllt ihn. Optionale Liste `--allowed-host` oder Netzbindung nur mit Token erlauben. | Review PR `fix/cors` |
| 14 | Projekt-Firmware | Firmware zum Projekt: lokaler Ordner und/oder Git-Repository (URL, Branch/Tag, Commit), Anzeige auf der Projektseite und über MCP. | Vorgabe 03.12.2026 |
