# Entwicklungsplan & Roadmap (Ferrite)

Dieses Dokument beschreibt die Architektur-Entscheidungen, das Datenmodell und die schrittweisen Meilensteine für die Umsetzung von **Ferrite**.

---

## 1. Technologie-Entscheidungen

| Bereich | Technologie | Begründung |
| :--- | :--- | :--- |
| **Core-Logik** | Rust (Workspace-Crate `ferrite-core`) | Speichersicherheit, hohe Performance beim BOM-Abgleich, keine Runtime-Abhängigkeiten. |
| **Datenbank** | `sqlx` (mit `any`, `sqlite`, `postgres`, `mysql`, `tls-rustls`) | SQLite wird statisch gelinkt (`bundled`); Postgres & MySQL laufen nativ ohne externe `.dll`/`.so`-Dateien. |
| **UI-Framework** | Flutter (Dart) | Schnelle Entwicklung komplexer Datentabellen (`trina_grid`), native Desktop-Builds + mobile Scanner-App aus einer Codebasis. |
| **Rust ↔ Flutter** | `flutter_rust_bridge` | Typsichere Code-Generierung zwischen Rust-Structs und Dart-Klassen; optionaler HTTP-Server (`axum`) für Mobile-Clients. |

---

## 2. Datenbank-Schema (Kern-Tabellen)

Das Schema ist kompatibel für SQLite, PostgreSQL und MariaDB ausgelegt:

* **`categories`**: Baumstruktur für Bauteilgruppen (`id`, `parent_id`, `name`, `default_footprint`).
* **`locations`**: Lagerorte (`id`, `parent_id`, `name`, `code`, `description` – z. B. `Regal A > Box 12 > Fach 04`).
* **`parts`**: Stammdaten der Bauteile (`id`, `category_id`, `mpn` [Herstellernummer], `manufacturer`, `value`, `package`, `description`, `min_stock`, `datasheet_path`).
* **`stock_items`**: Bestände je Lagerplatz (`id`, `part_id`, `location_id`, `quantity`, `lot_code`, `updated_at`) – ermöglicht die Lagerung desselben Bauteils an mehreren Orten (z. B. Rolle im Schrank + Reststreifen am Arbeitsplatz).
* **`suppliers` & `part_suppliers`**: Lieferantendaten (`supplier_id`, `part_id`, `sku` [Bestellnummer], `unit_price`, `currency`, `url`).
* **`projects` & `bom_items`**: Stücklistenverwaltung (`project_id`, `part_id`, `designators` [z. B. `R1, R2, R14`], `quantity_per_board`).
* **`stock_movements`**: Lückenloses Buchungsjournal (`id`, `part_id`, `location_id`, `delta`, `reason` [Einkauf, Projekt-Entnahme, Korrektur], `timestamp`).

---

## 3. Meilensteine

### Phase 1: Rust-Kern & Datenbank-Fundament (MVP-Backend)
- [ ] Cargo-Workspace anlegen (`ferrite-core`, `ferrite-cli`, `ferrite-server`).
- [ ] `sqlx`-Verbindungsmanager mit Unterstützung für SQLite (`WAL`-Modus), PostgreSQL und MySQL aufbauen.
- [ ] Datenbank-Migrationen für das Kern-Schema erstellen.
- [ ] CRUD-Operationen für Kategorien, Lagerplätze und Bauteile implementieren.
- [ ] Transaktionssichere Bestandsbuchungen (`einlagern`, `entnehmen`, `umlagerung`) inklusive `stock_movements`-Log umsetzen.

### Phase 2: Desktop-UI & Tabellen-Ansicht (Flutter)
- [ ] `flutter_rust_bridge` einrichten und Rust-Core anbinden.
- [ ] Hauptlayout mit Kategorien-Baum (links), Bauteil-Tabelle (`trina_grid`, Mitte) und Detail-Inspektor (rechts) bauen.
- [ ] Echtzeit-Suche & Filterung (nach Wert, Gehäuse, Lagerplatz, MPN, Volltext).
- [ ] Einrichtungs-Assistent für die Wahl zwischen lokaler SQLite-Datei und Netzwerk-Datenbank.

### Phase 3: Stücklisten (BOM) & KiCad-Integration
- [ ] Flexibler CSV/TSV-Importer für KiCad-Stücklisten (Spalten-Mapping für Reference, Value, Footprint, MPN).
- [ ] Projekt-Ansicht mit Verfügbarkeitsprüfung („Reicht der Bestand für X Platinen?“).
- [ ] Ein-Klick-Ausbuchung kompletter Platinen-Chargen mit automatischer Einkaufslisten-Generierung für Fehlteile.
- [ ] Optional: KiCad HTTP-Library-Endpoint (`ferrite-server`), damit KiCad Bauteile direkt aus Ferrite in den Schaltplan laden kann.

### Phase 4: Import, APIs & Hardware-Workflows
- [ ] Importer für bestehende **EleLa-Datenbanken** (Migration der vorhandenen Bestände).
- [ ] API-Anbindung für **DigiKey**, **Mouser** und **LCSC** (automatisches Ausfüllen von Beschreibung, Gehäuse und Datenblatt-Download).
- [ ] PDF-Generator für Lagerfach-Etiketten (QR-Code + Klartext).
- [ ] Mobile Companion-App (Android/iOS) zum Scannen der Lagerfach-QR-Codes und schnellen Ausbuchen am Regal.

---

## 4. Ordnerstruktur

```text
ferrite/
├── Cargo.toml                 # Rust Workspace
├── crates/
│   ├── ferrite-core/          # Datenbank, Models, BOM-Logik, API-Clients
│   ├── ferrite-cli/           # Kommandozeilen-Tool für Skripte & KiCad
│   └── ferrite-server/        # Optionaler REST- & KiCad-HTTP-Server
├── migrations/                # SQL-Migrationen (sqlite / postgres / mysql)
├── app/                       # Flutter Desktop- & Mobile-App
│   ├── lib/
│   │   ├── src/rust/          # Generierte flutter_rust_bridge Bindings
│   │   ├── screens/           # Hauptansichten (Lager, Projekte, Einstellungen)
│   │   └── widgets/           # Tabellen, Bauteil-Editor, Baumansicht
│   └── pubspec.yaml
├── README.md
└── PLAN.md
```
