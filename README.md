# ElageR

**Moderne, plattformübergreifende Elektronik-Lagerverwaltung – inspiriert von EleLa, angetrieben von Rust & Flutter.**

ElageR verwaltet elektronische Bauteile, Lagerplätze (Sortimentskästen, Rollen, Magazine), Bestellungen, Datenblätter und Projekt-Stücklisten (BOMs). Durch den in Rust geschriebenen Datenbank-Kern läuft die Anwendung lokal als portable Einzelplatz-Lösung (SQLite) oder im Netzwerk im Mehrbenutzerbetrieb (PostgreSQL / MariaDB) – komplett ohne externe Treiber-DLLs.

---

## Kernfunktionen

* **Bauteilverwaltung:** Strukturierte Kategorien, Parameter (Wert, Gehäuse/Footprint, Toleranz, Spannung/Leistung), Hersteller- und Bestellnummern.
* **Lagerplatz-System:** Hierarchische Verwaltung von Schränken, Schubladen, Sortimentskästen und SMD-Rollen inklusive Mindestbestands-Warnung.
* **Stücklisten (BOM) & Projekte:** Import von KiCad-Stücklisten (CSV/XML), automatischer Bestandsabgleich, Reservierung und Ausbuchung für Platinen-Chargen.
* **Distributor-Anbindung:** Abruf von Metadaten, Preisen und Datenblättern über APIs (z. B. DigiKey, Mouser, LCSC/Octopart).
* **Etiketten- & Barcode-Druck:** Generierung von QR-/Barcodes für Lagerfächer und Bauteilbeutel sowie direkter Scan am Regal (via Smartphone-App oder Handscanner).
* **Zero-DLL Datenbank-Flexibilität:**
  * **SQLite:** Statisch einkompiliert (`bundled`) für sofortigen Start ohne Installation.
  * **PostgreSQL & MariaDB/MySQL:** Native Rust-Treiber (`sqlx` + `rustls`) für den Mehrplatzbetrieb im Heimnetz oder Unternehmen.

---

## Architektur

Das Projekt trennt die Geschäfts- und Datenbanklogik strikt von der Benutzeroberfläche:

```text
┌───────────────────────────────────────────────────────────┐
│                Frontend (Flutter / Dart)                  │
│   Desktop (Windows, Linux, macOS) & Mobile (iOS/Android)  │
└─────────────────────────────┬─────────────────────────────┘
                              │ flutter_rust_bridge (FFI)
                              │ oder REST-API (axum)
┌─────────────────────────────▼─────────────────────────────┐
│                   ElageR Core (Rust)                     │
│  • Domain-Logik (Bestandsbuchung, BOM-Abgleich, Parser)   │
│  • Distributor-Clients (reqwest + serde)                  │
│  • Datenbank-Abstraktion (sqlx / SeaORM)                  │
└───────────┬─────────────────┬─────────────────┬───────────┘
            │                 │                 │
     ┌──────▼──────┐   ┌──────▼──────┐   ┌──────▼──────┐
     │   SQLite    │   │ PostgreSQL  │   │ MariaDB /   │
     │  (bundled)  │   │  (nativ)    │   │ MySQL       │
     └─────────────┘   └─────────────┘   └─────────────┘
```

---

## Schnellstart (Entwicklung)

### Voraussetzungen
* [Rust Toolchain](https://rustup.rs) (aktuelles Stable-Release)
* [Flutter SDK](https://flutter.dev) (inkl. Desktop-Support für Linux/Windows/macOS)
* `flutter_rust_bridge_codegen` (`cargo install flutter_rust_bridge_codegen`)

### Projekt bauen & starten
```bash
# 1. Repository klonen
git clone https://github.com
cd ElageR

# 2. Rust-Bindings für Flutter generieren
flutter_rust_bridge_codegen generate

# 3. Flutter-Anwendung starten (z. B. Linux oder Windows)
cd app
flutter run -d linux   # bzw. -d windows / -d macos
```

---

## Datenbank-Konfiguration

Beim ersten Start legt ElageR automatisch eine lokale `ElageR.db` (SQLite) an. Alternativ kann über die Einstellungen oder die Umgebungsvariable `ElageR_DB_URL` ein Server angebunden werden:

* **SQLite (Standard):** `sqlite://ElageR.db?mode=rwc`
* **PostgreSQL:** `postgres://user:passwort@192.168.1.10:5432/ElageR`
* **MariaDB / MySQL:** `mysql://user:passwort@192.168.1.10:3306/ElageR`

---

## Lizenz

Dieses Projekt steht unter der **MIT-Lizenz** (oder AGPLv3 – je nach gewünschter Lizenzwahl anpassen).
