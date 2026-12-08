// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! AI interface: Model Context Protocol (MCP) server.
//!
//! Transports: Streamable HTTP (`POST /mcp`, JSON responses), the local IPC
//! channel of the running instance (see `instance`; `elager --mcp` proxies
//! stdio to it) and, test-only, stdio directly. Every tool calls the same `domain` functions as the GUI,
//! so an AI agent sees and changes exactly what a user would – with its own
//! user name in movements and audit trail.

use crate::api::{check_token, Shared};
use crate::db::crud::data_from_json;
use crate::db::{Row, RowExt, Value};
use crate::domain::{self, codes, misc, orders, parts, projects, search, stock, Actor};
use anyhow::{anyhow, Result};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value as J};

const SERVER_INSTRUCTIONS: &str = "ElageR manages an electronics parts inventory stored in an EleLa-compatible database. \
Model: a part (bauteil) has variants (bauteilvariante: package, manufacturer, article number). Stock is kept per variant \
and storage place (bauteilkiste = entry in a box/kiste, with compartment Lagernr). Every stock change is journaled \
(bauteilbewegung). Typical flow: search → get_part → book_stock / create_order. Quantities in book_stock are pieces; \
negative = withdrawal. Order quantities are packs (VPE). Addresses (suppliers, manufacturers, customers): \
list_addresses, create_address, update_address; logins and bank details are never shown or changed. \
Messages from the server are German. \
Always confirm with the user before changing stock or orders unless they asked for it explicitly.";

struct Tool {
    name: &'static str,
    description: &'static str,
    schema: fn() -> J,
    read_only: bool,
    destructive: bool,
}

fn obj(props: J, required: &[&str]) -> J {
    json!({"type": "object", "properties": props, "required": required})
}

fn tools() -> Vec<Tool> {
    vec![
        Tool { name: "overview", description: "Inventory overview: counts, stock value, items below minimum, open orders, latest movements.", schema: || obj(json!({}), &[]), read_only: true, destructive: false },
        Tool { name: "search", description: "Global search over parts, variants (article no., SMD marking, barcode/EAN), supplier order numbers, boxes, projects, addresses, packages and knowledge base.", schema: || obj(json!({"query": {"type": "string"}, "limit": {"type": "integer", "default": 30}}), &["query"]), read_only: true, destructive: false },
        Tool { name: "list_types", description: "Category tree of parts (tree_typ) with part counts.", schema: || obj(json!({}), &[]), read_only: true, destructive: false },
        Tool { name: "list_parts", description: "List parts with total stock. Filters: type (incl. subtypes), free text, only in stock, only below minimum.", schema: || obj(json!({"type_id": {"type": "integer"}, "query": {"type": "string"}, "in_stock_only": {"type": "boolean"}, "below_minimum": {"type": "boolean"}, "limit": {"type": "integer", "default": 50}, "offset": {"type": "integer"}}), &[]), read_only: true, destructive: false },
        Tool { name: "get_part", description: "Full detail of a part: variants with stock and their CAD files (cad_files: STEP, SolidCraft … linked to the variant, with id, kind, exists), storage places (bauteilkiste entries), supplier offers and prices, recent movements, projects using it, open orders.", schema: || obj(json!({"part_id": {"type": "integer"}}), &["part_id"]), read_only: true, destructive: false },
        Tool { name: "list_boxes", description: "Storage boxes/places (kiste) with number of entries and pieces.", schema: || obj(json!({}), &[]), read_only: true, destructive: false },
        Tool { name: "box_contents", description: "What lies in a box (0 = entries without box).", schema: || obj(json!({"box_id": {"type": "integer"}}), &["box_id"]), read_only: true, destructive: false },
        Tool { name: "below_minimum", description: "Storage entries whose quantity is at or below their minimum quantity, with quantity already on order.", schema: || obj(json!({}), &[]), read_only: true, destructive: false },
        Tool { name: "recent_movements", description: "Latest stock movements of all parts.", schema: || obj(json!({"limit": {"type": "integer", "default": 50}}), &[]), read_only: true, destructive: false },
        Tool { name: "list_packages", description: "Packages/footprints (gehause). Optional family filter (path as in list_package_families, sub-families included; empty string = packages without family).", schema: || obj(json!({"query": {"type": "string"}, "family": {"type": "string", "description": "e.g. IC or IC/DIP"}}), &[]), read_only: true, destructive: false },
        Tool { name: "list_package_families", description: "Package families as a tree with package counts. A family is the package's type field as a path separated by '/' (EleLa convention, e.g. 'IC/DIP' = family DIP under IC); set it with create_package/update_package type.", schema: || obj(json!({}), &[]), read_only: true, destructive: false },
        Tool { name: "set_package_family", description: "Put several packages into a family at once (path like 'Bedrahtet/DIP', created if new; '' = without family), e.g. all DIP packages under Bedrahtet/DIP. Returns the number of changed packages.", schema: || obj(json!({"package_ids": {"type": "array", "items": {"type": "integer"}}, "family": {"type": "string"}}), &["package_ids", "family"]), read_only: false, destructive: false },
        Tool { name: "rename_package_family", description: "Rename or move a package family: every package in it (and its sub-families) gets the new path instead, e.g. from 'DIP' to 'IC/DIP' moves DIP under IC; to '' removes the family from these packages (its sub-families move up one level). Sub-families landing on existing families are merged with them; merging or removing cannot be undone. Returns the number of changed packages.", schema: || obj(json!({"from": {"type": "string"}, "to": {"type": "string"}}), &["from", "to"]), read_only: false, destructive: true },
        Tool { name: "list_addresses", description: "Suppliers, manufacturers, customers (without stored passwords).", schema: || obj(json!({"query": {"type": "string"}, "role": {"type": "string", "enum": ["lieferant", "hersteller", "kunde"]}}), &[]), read_only: true, destructive: false },
        Tool { name: "create_address", description: "Create an address (supplier, manufacturer and/or customer; set the role flags). Name (Bezeichnung) is required and must be unique. Logins and bank details cannot be set here.", schema: || obj(adr_props(false), &["name"]), read_only: false, destructive: false },
        Tool { name: "update_address", description: "Change fields of an address by id; only the given fields change (null or an empty string clears a field; role flags also accept 1/0). Logins and bank details are never changed.", schema: || obj(adr_props(true), &["address_id"]), read_only: false, destructive: false },
        Tool { name: "codes", description: "Meaning of numeric status codes (variant status, order status, condition, RoHS, kind).", schema: || obj(json!({}), &[]), read_only: true, destructive: false },
        Tool { name: "book_stock", description: "Book stock in (+) or out (-) in pieces. Identify the place by bauteilkiste_id, or by variant_id (+ optional box_id). Writes a movement journal entry.", schema: || obj(json!({"bauteilkiste_id": {"type": "integer"}, "variant_id": {"type": "integer"}, "box_id": {"type": "integer"}, "quantity": {"type": "number", "description": "pieces, negative = withdrawal"}, "reason": {"type": "string"}, "project_id": {"type": "integer"}}), &["quantity"]), read_only: false, destructive: false },
        Tool { name: "set_stock_count", description: "Stocktaking: set the counted quantity of a storage entry (books the difference).", schema: || obj(json!({"bauteilkiste_id": {"type": "integer"}, "quantity": {"type": "number"}, "reason": {"type": "string"}}), &["bauteilkiste_id", "quantity"]), read_only: false, destructive: false },
        Tool { name: "transfer_stock", description: "Move pieces from one storage entry into another box (optional compartment).", schema: || obj(json!({"from_bauteilkiste_id": {"type": "integer"}, "to_box_id": {"type": "integer"}, "quantity": {"type": "number"}, "to_compartment": {"type": "string"}}), &["from_bauteilkiste_id", "to_box_id", "quantity"]), read_only: false, destructive: false },
        Tool { name: "create_part", description: "Create a part (name must be unique) in a category (type_id, required).", schema: || obj(field_props(PART_FIELDS, None), &["name", "type_id"]), read_only: false, destructive: false },
        Tool { name: "update_part", description: "Change fields of a part by id; only the given fields change (null or an empty string clears a text field; name and type_id cannot be cleared).", schema: || obj(field_props(PART_FIELDS, Some("part_id")), &["part_id"]), read_only: false, destructive: false },
        Tool { name: "create_variant", description: "Create a variant of a part; optional initial stock in a box.", schema: || obj(variant_create_props(), &["part_id"]), read_only: false, destructive: false },
        Tool { name: "update_variant", description: "Change fields of a variant by id; only the given fields change (null or an empty string clears a field). Stock is changed with book_stock, not here.", schema: || obj(field_props(VARIANT_FIELDS, Some("variant_id")), &["variant_id"]), read_only: false, destructive: false },
        Tool { name: "create_package", description: "Create a package/footprint (gehause), e.g. DIP 8, SOIC-8, TO-220. Name must be unique (see list_packages).", schema: || obj(field_props(PACKAGE_FIELDS, None), &["name"]), read_only: false, destructive: false },
        Tool { name: "update_package", description: "Change fields of a package by id; only the given fields change (null or an empty string clears a field; the name cannot be cleared).", schema: || obj(field_props(PACKAGE_FIELDS, Some("package_id")), &["package_id"]), read_only: false, destructive: false },
        Tool { name: "add_photo", description: "Store a picture (JPG, PNG, GIF or BMP, max. 10 MiB) for a part, variant, package, box, address, project or category. Exactly one source: path (file on the server, as for read_file), data (base64) or clipboard: true (the clipboard of the server's desktop session, e.g. after the user copied a picture). The first picture becomes the main picture; main: true makes a later one the main picture. Returns the photo id.", schema: || obj(json!({"kind": {"type": "string", "enum": photo_kinds()}, "id": {"type": "integer"}, "path": {"type": "string"}, "data": {"type": "string", "description": "base64, optionally as data: URL"}, "clipboard": {"type": "boolean"}, "name": {"type": "string", "description": "caption"}, "main": {"type": "boolean"}}), &["kind", "id"]), read_only: false, destructive: false },
        Tool { name: "list_photos", description: "Pictures of a part, variant, package, box, address, project or category (id, caption, type, main flag; no image data).", schema: || obj(json!({"kind": {"type": "string", "enum": photo_kinds()}, "id": {"type": "integer"}}), &["kind", "id"]), read_only: true, destructive: false },
        Tool { name: "set_photo", description: "Make a picture the main picture of a row (photo_id from add_photo or list_photos; a picture of another entry is copied, pictures are never shared); photo_id null removes the main picture (the picture itself stays).", schema: || obj(json!({"kind": {"type": "string", "enum": photo_kinds()}, "id": {"type": "integer"}, "photo_id": {"type": ["integer", "null"]}}), &["kind", "id", "photo_id"]), read_only: false, destructive: false },
        Tool { name: "delete_photo", description: "Delete a picture; rows that use it as main picture lose it.", schema: || obj(json!({"photo_id": {"type": "integer"}}), &["photo_id"]), read_only: false, destructive: true },
        Tool { name: "add_supplier_offer", description: "Add a supplier offer (order number, unit price per pack, pack size, price break quantity) to a variant.", schema: || obj(json!({"variant_id": {"type": "integer"}, "supplier_id": {"type": "integer"}, "order_no": {"type": "string"}, "unit_price": {"type": "number"}, "pack_size": {"type": "number"}, "from_quantity": {"type": "number"}}), &["variant_id", "supplier_id"]), read_only: false, destructive: false },
        Tool { name: "list_orders", description: "Order list (suggestions and open orders) or archive. Status codes: 0 open, 1 ordered, 2 delivered, 3 stored, 4 later, 5 partial delivery, 6 cancelled.", schema: || obj(json!({"archive": {"type": "boolean"}, "status": {"type": "array", "items": {"type": "integer"}}, "supplier_id": {"type": "integer"}, "project_id": {"type": "integer"}, "query": {"type": "string"}}), &[]), read_only: true, destructive: false },
        Tool { name: "create_order", description: "Put a variant on the order list (status open). Picks the cheapest supplier offer for the quantity (packs).", schema: || obj(json!({"variant_id": {"type": "integer"}, "quantity": {"type": "number", "description": "packs (VPE)"}, "project_id": {"type": "integer"}, "supplier_id": {"type": "integer"}, "note": {"type": "string"}, "allow_duplicate": {"type": "boolean"}}), &["variant_id"]), read_only: false, destructive: false },
        Tool { name: "set_order_status", description: "Change the status of an order line.", schema: || obj(json!({"order_id": {"type": "integer"}, "status": {"type": "integer"}}), &["order_id", "status"]), read_only: false, destructive: false },
        Tool { name: "receive_order", description: "Book a delivered order line into stock (pieces = packs × pack size); updates the weighted purchase price.", schema: || obj(json!({"order_id": {"type": "integer"}, "quantity": {"type": "number", "description": "packs received; default = rest"}, "bauteilkiste_id": {"type": "integer"}, "box_id": {"type": "integer"}}), &["order_id"]), read_only: false, destructive: false },
        Tool { name: "list_projects", description: "Projects/devices with number of BOM positions.", schema: || obj(json!({"query": {"type": "string"}}), &[]), read_only: true, destructive: false },
        Tool { name: "project_files", description: "Files in the project folder (projekt.Handbuch), recursive, each with kind pdf|kicad|gerber|image|cad|doc|archive|other. Optional kind filter. Needs a server started with --doc-root.", schema: || obj(json!({"project_id": {"type": "integer"}, "kind": {"type": "string", "enum": ["pdf", "kicad", "gerber", "image", "cad", "doc", "archive", "other"]}}), &["project_id"]), read_only: true, destructive: false },
        Tool { name: "read_file", description: "Text content of a document file (KiCad schematic/PCB, Gerber, CSV, TXT …) by path as returned by project_files or stored in EleLa. Max 512 KiB; binary files (PDF, images) are refused.", schema: || obj(json!({"path": {"type": "string"}}), &["path"]), read_only: true, destructive: false },
        Tool { name: "get_project", description: "Project with its BOM positions and available stock per position.", schema: || obj(json!({"project_id": {"type": "integer"}}), &["project_id"]), read_only: true, destructive: false },
        Tool { name: "project_summary", description: "Summed bill of materials (Summenstückliste) for N boards: one line per part variant with designators, values, package, quantity per board and total, stock, shortfall, cheapest supplier offer (supplier, order number, piece price, order quantity, cost) and the total cost of the missing parts.", schema: || obj(json!({"project_id": {"type": "integer"}, "quantity": {"type": "number", "default": 1}}), &["project_id"]), read_only: true, destructive: false },
        Tool { name: "project_availability", description: "Can we build N boards? Need vs. available stock per variant, incl. related (interchangeable) variants.", schema: || obj(json!({"project_id": {"type": "integer"}, "quantity": {"type": "number", "default": 1}}), &["project_id"]), read_only: true, destructive: false },
        Tool { name: "produce_project", description: "Book all parts for N boards out of stock (fails without change if anything is missing).", schema: || obj(json!({"project_id": {"type": "integer"}, "quantity": {"type": "number"}, "use_related": {"type": "boolean"}}), &["project_id", "quantity"]), read_only: false, destructive: true },
        Tool { name: "order_missing", description: "Create order lines for all parts missing to build N boards.", schema: || obj(json!({"project_id": {"type": "integer"}, "quantity": {"type": "number"}}), &["project_id", "quantity"]), read_only: false, destructive: false },
        Tool { name: "import_bom", description: "Import a bill of materials into a project: either csv (KiCad BOM export, CSV/TSV) or schematic (path of a .kicad_sch, e.g. from project_files; sub-sheets are read too). Matches parts by MPN, by electrical value (33k = 'R 33 KOhm', 3p3, 10 uF) or part number, plus package. Lines with match_by '… (Gehäuse fehlt)' are assigned to the part only (bauteil_id, no variante_id): the package is not in stock. Ambiguous or unknown parts stay unassigned. Use dry_run first and check the matches.", schema: || obj(json!({"project_id": {"type": "integer"}, "csv": {"type": "string"}, "schematic": {"type": "string"}, "replace": {"type": "boolean"}, "dry_run": {"type": "boolean", "default": true}}), &["project_id"]), read_only: false, destructive: true },
        Tool { name: "link_cad_file", description: "Link a CAD file (STEP, SolidCraft .sc, GLB, STL, OBJ, WRL, FreeCAD, Fusion …) directly to a variant, independent of its package. Path as on the server or in EleLa form. Needs the ElageR extension v2 (table elager_cad).", schema: || obj(json!({"variant_id": {"type": "integer"}, "path": {"type": "string"}, "bemerkung": {"type": "string", "description": "note"}}), &["variant_id", "path"]), read_only: false, destructive: false },
        Tool { name: "unlink_cad_file", description: "Remove the link of a CAD file from its variant (id from get_part cad_files); the file itself stays.", schema: || obj(json!({"id": {"type": "integer"}}), &["id"]), read_only: false, destructive: true },
        Tool { name: "audit_trail", description: "Who changed what and when (requires the ElageR DDL extension).", schema: || obj(json!({"table": {"type": "string"}, "row_id": {"type": "integer"}, "limit": {"type": "integer", "default": 50}}), &[]), read_only: true, destructive: false },
    ]
}

/// Text arguments of create_address/update_address and their `adr` columns.
const ADR_TEXT: &[(&str, &str)] = &[
    ("name", "bezeichnung"),
    ("company", "firma"),
    ("contact", "name"),
    ("street", "strasse"),
    ("zip", "plz"),
    ("city", "ort"),
    ("country", "land"),
    ("phone", "telefon"),
    ("phone2", "telefon2"),
    ("mobile", "mobil"),
    ("fax", "fax"),
    ("email", "email"),
    ("email2", "email2"),
    ("website", "internet"),
    ("customer_no", "kundnr"),
    ("vat_id", "usstid"),
    ("note", "bemerkung"),
];
/// Role flags (booleans) of an address.
const ADR_FLAGS: &[(&str, &str)] = &[("supplier", "lieferant"), ("manufacturer", "hersteller"), ("customer", "kunde"), ("blocked", "gesperrt")];

fn adr_props(update: bool) -> J {
    let mut p = serde_json::Map::new();
    if update {
        p.insert("address_id".into(), json!({"type": "integer"}));
    }
    for (k, _) in ADR_TEXT {
        let d = match *k {
            "name" => "short name (Bezeichnung), unique",
            "contact" => "contact person",
            "customer_no" => "our customer number at this company",
            "vat_id" => "VAT ID (USt-IdNr.)",
            _ => "",
        };
        p.insert((*k).into(), if d.is_empty() { json!({"type": "string"}) } else { json!({"type": "string", "description": d}) });
    }
    for (k, _) in ADR_FLAGS {
        p.insert((*k).into(), json!({"type": "boolean"}));
    }
    p.insert("discount".into(), json!({"type": ["number", "null"], "description": "discount in percent, null clears"}));
    p.insert("rating".into(), json!({"type": ["integer", "null"]}));
    J::Object(p)
}

/// Address fields from tool arguments; only keys present in `a` are set, `null`
/// (or an empty text) clears a field. Wrong types are refused, not ignored.
fn adr_data(a: &J) -> Result<crate::db::crud::Data> {
    let mut d = crate::db::crud::Data::new();
    for (k, col) in ADR_TEXT {
        let v = match a.get(*k) {
            None => continue,
            Some(J::Null) => Value::Null,
            Some(J::String(s)) if s.trim().is_empty() => Value::Null,
            Some(J::String(s)) => Value::Text(s.trim().to_string()),
            // e.g. a postcode or customer number given as number
            Some(J::Number(n)) => Value::Text(n.to_string()),
            Some(_) => return Err(domain::invalid(format!("Parameter {k} muss Text sein"))),
        };
        d.insert((*col).into(), v);
    }
    for (k, col) in ADR_FLAGS {
        let v = match a.get(*k) {
            None => continue,
            Some(J::Null) => Value::Null,
            Some(J::Bool(b)) => Value::Int(*b as i64),
            Some(J::Number(n)) if n.as_f64() == Some(0.0) || n.as_f64() == Some(1.0) => Value::Int(n.as_f64().unwrap_or(0.0) as i64),
            Some(J::String(s)) if matches!(s.trim(), "0" | "1" | "true" | "false") => Value::Int(matches!(s.trim(), "1" | "true") as i64),
            Some(_) => return Err(domain::invalid(format!("Parameter {k} muss true/false (oder 1/0) sein"))),
        };
        d.insert((*col).into(), v);
    }
    match a.get("discount") {
        None => {}
        Some(J::Null) => {
            d.insert("rabatt".into(), Value::Null);
        }
        Some(_) => {
            let f = arg_f(a, "discount").ok_or_else(|| domain::invalid("Parameter discount muss eine Zahl sein (Prozent)"))?;
            d.insert("rabatt".into(), Value::Float(f));
        }
    }
    match a.get("rating") {
        None => {}
        Some(J::Null) => {
            d.insert("bewertung".into(), Value::Null);
        }
        Some(v) => {
            let i = v
                .as_i64()
                .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
                .or_else(|| v.as_str()?.trim().parse().ok())
                .ok_or_else(|| domain::invalid("Parameter rating muss eine ganze Zahl sein"))?;
            d.insert("bewertung".into(), Value::Int(i));
        }
    }
    Ok(d)
}

/// Text arguments longer than their `adr` column allows, named as parameters
/// (generic_save would name the column instead).
async fn check_adr_lengths(db: &crate::db::Db, d: &crate::db::crud::Data) -> Result<()> {
    let schema = db.schema().await;
    for (k, col) in ADR_TEXT {
        if let Some((_, max)) = d.get(*col).and_then(|v| misc::too_long(&schema, "adr", col, v)) {
            return Err(domain::invalid(format!("Parameter {k}: höchstens {max} Zeichen")));
        }
    }
    Ok(())
}

/// Kind of an editable field of create/update tools.
#[derive(Clone, Copy)]
enum F {
    Text,
    Int,
    Float,
    Flag,
    /// Id of a row of this table (checked), German label.
    Ref(&'static str, &'static str),
}

/// Argument, column, kind, description.
type Field = (&'static str, &'static str, F, &'static str);

const PART_FIELDS: &[Field] = &[
    ("name", "bezeichnung", F::Text, "name (Bezeichnung), unique, e.g. 'OSC 20.0000'"),
    ("type_id", "tree_typ_id", F::Ref("tree_typ", "Kategorie"), "category (list_types)"),
    ("description", "beschreibung", F::Text, ""),
    ("datasheet", "handbuch", F::Text, "path or URL"),
    ("library", "library", F::Text, "CAD symbol library"),
    ("info", "info", F::Text, "short info"),
    ("photo_id", "foto_id", F::Ref("foto", "Bild"), "main picture (add_photo, list_photos); a picture of another entry is copied"),
];

const VARIANT_FIELDS: &[Field] = &[
    ("name", "bezeichnung", F::Text, "variant name, e.g. value or package"),
    ("package_id", "gehause_id", F::Ref("gehause", "Gehäuse"), "package (list_packages, create_package)"),
    ("manufacturer_id", "adr_id", F::Ref("adr", "Hersteller"), "manufacturer address (list_addresses role hersteller)"),
    ("article_no", "artikelnr", F::Text, "manufacturer part number (MPN)"),
    ("article_no2", "artikelnr2", F::Text, "second article number"),
    ("smd", "smd", F::Flag, "surface mount"),
    ("smd_marking", "smd_text", F::Text, "SMD marking code"),
    ("unit_price", "epreis", F::Float, "price per piece"),
    ("datasheet", "handbuch", F::Text, "path or URL"),
    ("library", "library", F::Text, "CAD footprint library"),
    ("pinout", "pinout", F::Text, ""),
    ("barcode", "barcode", F::Text, ""),
    ("ean", "ean", F::Text, "EAN/GTIN"),
    ("unit", "einheit", F::Text, "unit, default pieces"),
    ("weight", "gewicht", F::Float, "weight in g"),
    ("status", "status", F::Int, "variant status (codes)"),
    ("info", "info", F::Text, "short info"),
    ("note", "bemerkung", F::Text, ""),
    ("photo_id", "foto_id", F::Ref("foto", "Bild"), "main picture (add_photo, list_photos); a picture of another entry is copied"),
];

const PACKAGE_FIELDS: &[Field] = &[
    ("name", "bezeichnung", F::Text, "name (Bezeichnung), unique, e.g. 'DIP 8'"),
    ("type", "typ", F::Text, "family as path separated by '/', e.g. IC/DIP, IC/SO, TO, Diode (list_package_families)"),
    ("norm_name", "normbez", F::Text, "standard designation (JEDEC, IEC …)"),
    ("manufacturer_name", "herstellerbez", F::Text, "manufacturer's designation"),
    ("pins", "pins", F::Int, "number of pins"),
    ("pitch", "raster", F::Float, "pin pitch in mm, e.g. 2.54"),
    ("smd", "smd", F::Flag, "surface mount"),
    ("library", "library", F::Text, "CAD footprint, e.g. Package_DIP:DIP-8_W7.62mm"),
    ("weight", "gewicht", F::Float, "weight in g"),
    ("datasheet", "handbuch", F::Text, "path or URL of a drawing"),
    ("info", "info", F::Text, "short info"),
    ("note", "bemerkung", F::Text, ""),
    ("photo_id", "foto_id", F::Ref("foto", "Bild"), "main picture (add_photo, list_photos); a picture of another entry is copied"),
];

fn photo_kinds() -> Vec<&'static str> {
    domain::photos::KINDS.iter().map(|k| k.0).collect()
}

fn field_props(fields: &[Field], id: Option<&str>) -> J {
    let mut p = serde_json::Map::new();
    if let Some(id) = id {
        p.insert(id.into(), json!({"type": "integer"}));
    }
    for (k, _, kind, desc) in fields {
        let t = match kind {
            F::Text => "string",
            F::Int | F::Ref(..) => "integer",
            F::Float => "number",
            F::Flag => "boolean",
        };
        let mut o = json!({"type": t});
        if !desc.is_empty() {
            o["description"] = json!(desc);
        }
        p.insert((*k).into(), o);
    }
    J::Object(p)
}

fn variant_create_props() -> J {
    let mut p = field_props(VARIANT_FIELDS, Some("part_id"));
    for (k, t, d) in [("quantity", "number", "initial stock in pieces"), ("box_id", "integer", "box of the initial storage entry"), ("min_quantity", "number", "minimum quantity of that entry")] {
        p[k] = json!({"type": t, "description": d});
    }
    p
}

/// Columns EleLa declares NOT NULL: never cleared through the tools.
const NOT_NULL: &[(&str, &str)] = &[
    ("bauteil", "bezeichnung"),
    ("bauteil", "tree_typ_id"),
    ("bauteilvariante", "smd"),
    ("bauteilvariante", "status"),
    ("gehause", "bezeichnung"),
    ("gehause", "status"),
];

/// Number argument: finite, `None` if missing or not a number.
fn finite(a: &J, k: &str) -> Option<f64> {
    arg_f(a, k).filter(|f| f.is_finite())
}

/// Given fields of `a` as columns of `table`: checked types, lengths and
/// references. null or "" clears a field.
async fn field_data(db: &crate::db::Db, table: &str, fields: &[Field], a: &J) -> Result<crate::db::crud::Data> {
    let schema = db.schema().await;
    let mut d = crate::db::crud::Data::new();
    for (k, col, kind, _) in fields {
        let Some(v) = a.get(*k) else { continue };
        if !schema.has_col(table, col) {
            return Err(domain::invalid(format!("Parameter {k}: diese Datenbank hat keine Spalte {col}")));
        }
        let bad = |what: &str| domain::invalid(format!("Parameter {k} muss {what} sein"));
        let val = match (kind, v) {
            (_, J::Null) => Value::Null,
            (_, J::String(s)) if s.trim().is_empty() => Value::Null,
            (F::Text, J::String(s)) => Value::Text(s.trim().to_string()),
            (F::Text, J::Number(n)) => Value::Text(n.to_string()),
            (F::Text, _) => return Err(bad("Text")),
            (F::Float, _) => Value::Float(finite(a, k).ok_or_else(|| bad("eine Zahl"))?),
            (F::Int | F::Ref(..), _) => {
                let f = finite(a, k).ok_or_else(|| bad("eine ganze Zahl"))?;
                if f.fract() != 0.0 || f.abs() > 9.0e15 {
                    return Err(bad("eine ganze Zahl"));
                }
                Value::Int(f as i64)
            }
            (F::Flag, J::Bool(b)) => Value::Int(*b as i64),
            (F::Flag, J::Number(n)) if matches!(n.as_i64(), Some(0 | 1)) => Value::Int(n.as_i64().unwrap_or(0)),
            (F::Flag, _) => return Err(bad("true/false")),
        };
        if matches!(val, Value::Null) && NOT_NULL.contains(&(table, col)) {
            return Err(domain::invalid(format!("Parameter {k} darf nicht leer sein")));
        }
        if let (F::Ref(t, label), Value::Int(id)) = (kind, &val) {
            if db.query_one(&format!("SELECT ID FROM {t} WHERE ID = ?"), &[Value::Int(*id)]).await?.is_none() {
                return Err(domain::not_found(format!("{label} #{id} nicht gefunden (Parameter {k})")));
            }
        }
        if let Some((_, max)) = misc::too_long(&schema, table, col, &val) {
            return Err(domain::invalid(format!("Parameter {k}: höchstens {max} Zeichen")));
        }
        let val = if matches!(val, Value::Null) { schema.coerce(table, col, Value::Null) } else { val };
        d.insert((*col).into(), val);
    }
    Ok(d)
}

/// `photo_id` of the create/update tools: taken out of the column data and set
/// afterwards through the picture groups (photos::assign), never written raw.
/// The photo_id argument: None = not given, Some(None) = remove the main picture.
fn photo_arg(photo: &Option<Value>) -> Option<Option<i64>> {
    photo.as_ref().map(|v| match v {
        Value::Null | Value::NullOf(_) => None,
        v => v.as_i64(),
    })
}

/// Checks the picture change before the row's fields are written (see
/// [`domain::photos::precheck`]); `id` None for a row about to be created.
async fn check_photo(db: &crate::db::Db, kind: &str, id: Option<i64>, photo: &Option<Value>) -> Result<()> {
    match photo_arg(photo) {
        Some(p) => domain::photos::precheck(db, kind, id, p).await,
        None => Ok(()),
    }
}

async fn apply_photo(db: &crate::db::Db, actor: &Actor, kind: &str, id: i64, photo: Option<Value>) -> Result<()> {
    if let Some(p) = photo_arg(&photo) {
        domain::photos::assign(db, actor, kind, id, p).await?;
    }
    Ok(())
}

/// After a create: a failing picture step still reports the new id, so the
/// AI does not create the row a second time.
async fn apply_photo_created(db: &crate::db::Db, actor: &Actor, kind: &str, id: i64, photo: Option<Value>) -> Result<()> {
    apply_photo(db, actor, kind, id, photo)
        .await
        .map_err(|e| anyhow!("#{id} wurde angelegt, das Bild aber nicht gesetzt: {e}"))
}

/// Picture bytes and file name from exactly one source of add_photo.
async fn photo_source(st: &Shared, a: &J) -> Result<(Vec<u8>, Option<String>)> {
    use base64::Engine;
    let path = arg_s(a, "path");
    let data = arg_s(a, "data");
    let clip = arg_b(a, "clipboard").unwrap_or(false);
    match (path, data, clip) {
        (Some(path), None, false) => {
            let p = crate::api::resolve_blocking(st, &path).await?.filter(|p| p.is_file())
                .ok_or_else(|| domain::not_found("Datei nicht gefunden oder nicht freigegeben"))?;
            let len = tokio::fs::metadata(&p).await?.len();
            if len > domain::photos::MAX_BYTES as u64 {
                return Err(domain::invalid(format!("Bild ist zu groß ({} KiB, max. {} MiB)", len / 1024, domain::photos::MAX_BYTES >> 20)));
            }
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
            Ok((tokio::fs::read(&p).await?, name))
        }
        (None, Some(data), false) => {
            let b64 = match data.split_once(";base64,") {
                Some((head, rest)) if head.starts_with("data:") => rest,
                _ => data.as_str(),
            };
            let clean: String = b64.chars().filter(|c| !c.is_whitespace()).collect();
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(clean.trim_end_matches('=').to_string() + &"=".repeat((4 - clean.trim_end_matches('=').len() % 4) % 4))
                .map_err(|_| domain::invalid("data ist kein gültiges Base64"))?;
            Ok((bytes, None))
        }
        // the server's desktop clipboard belongs to whoever sits at that machine
        (None, None, true) if !st.loopback_only => Err(domain::invalid(
            "Die Zwischenablage des Servers ist nur erreichbar, wenn ElageR lokal läuft (nicht im Netzwerk)",
        )),
        (None, None, true) => Ok((domain::photos::from_clipboard().await?, None)),
        (None, None, false) => Err(domain::invalid("Bildquelle fehlt: path, data oder clipboard: true angeben")),
        _ => Err(domain::invalid("Nur eine Bildquelle angeben: path, data oder clipboard")),
    }
}

fn arg_i(a: &J, k: &str) -> Option<i64> {
    a.get(k).and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).or_else(|| v.as_str()?.parse().ok()))
}
fn arg_f(a: &J, k: &str) -> Option<f64> {
    a.get(k).and_then(|v| v.as_f64().or_else(|| v.as_str()?.replace(',', ".").parse().ok()))
}
fn arg_s(a: &J, k: &str) -> Option<String> {
    a.get(k).and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty())
}
fn arg_b(a: &J, k: &str) -> Option<bool> {
    a.get(k).and_then(|v| v.as_bool())
}
fn need_i(a: &J, k: &str) -> Result<i64> {
    arg_i(a, k).ok_or_else(|| domain::invalid(format!("Parameter {k} fehlt")))
}
fn need_f(a: &J, k: &str) -> Result<f64> {
    arg_f(a, k).ok_or_else(|| domain::invalid(format!("Parameter {k} fehlt")))
}

fn rows(r: Vec<Row>) -> J {
    J::Array(r.into_iter().map(|r| serde_json::to_value(misc::strip_secrets(r)).unwrap_or(J::Null)).collect())
}

/// Per-connection restrictions of an MCP client (IPC). They can only narrow
/// what the instance allows, never widen it.
#[derive(Default, Clone, Debug)]
pub struct Session {
    /// The client asked for read-only access (`--ai-readonly`/`--readonly`).
    pub readonly: bool,
    /// User name for changes instead of the instance's `--ai-user`.
    pub ai_user: Option<String>,
}

impl Session {
    fn readonly(&self, st: &Shared) -> bool {
        self.readonly || st.ai_readonly || st.db.readonly
    }
}

async fn call_tool(st: &Shared, sess: &Session, name: &str, a: &J) -> Result<J> {
    let tool = tools().into_iter().find(|t| t.name == name).ok_or_else(|| anyhow!("Unbekanntes Werkzeug: {name}"))?;
    if !tool.read_only && sess.readonly(st) {
        return Err(domain::conflict("Die KI-Schnittstelle ist schreibgeschützt (--ai-readonly)"));
    }
    let db = &st.db;
    let actor = Actor::new(sess.ai_user.clone().unwrap_or_else(|| st.ai_user.clone()));
    let v = match name {
        "overview" => serde_json::to_value(misc::overview(db).await?)?,
        "search" => serde_json::to_value(search::search(db, &arg_s(a, "query").unwrap_or_default(), arg_i(a, "limit").unwrap_or(30)).await?)?,
        "list_types" => serde_json::to_value(parts::type_tree(db).await?)?,
        "list_parts" => serde_json::to_value(
            parts::list_parts(
                db,
                &parts::PartFilter {
                    typ: arg_i(a, "type_id"),
                    q: arg_s(a, "query"),
                    nur_bestand: arg_b(a, "in_stock_only"),
                    unter_min: arg_b(a, "below_minimum"),
                    limit: Some(arg_i(a, "limit").unwrap_or(50)),
                    offset: arg_i(a, "offset"),
                },
            )
            .await?,
        )?,
        "get_part" => {
            let mut d = serde_json::to_value(parts::part_detail(db, need_i(a, "part_id")?).await?)?;
            if let Some(l) = d.get_mut("lieferanten").and_then(|l| l.as_array_mut()) {
                for x in l.iter_mut() {
                    if let Some(o) = x.as_object_mut() {
                        for c in misc::SECRET_COLUMNS {
                            o.remove(*c);
                        }
                    }
                }
            }
            if let Some(vs) = d.get_mut("varianten").and_then(|v| v.as_array_mut()) {
                let guids: Vec<String> = vs.iter().filter_map(|v| v.get("idguid")?.as_str().map(str::to_string)).collect();
                let mut files = domain::cadfiles::files_by_guid(db, &st.files, &guids).await?;
                for v in vs.iter_mut() {
                    let list = v.get("idguid").and_then(|g| g.as_str()).and_then(|g| files.remove(g)).unwrap_or_default();
                    if let Some(o) = v.as_object_mut() {
                        o.insert("cad_files".into(), serde_json::to_value(list)?);
                    }
                }
            }
            d
        }
        "list_boxes" => rows(misc::boxes(db).await?),
        "box_contents" => {
            let id = need_i(a, "box_id")?;
            rows(misc::box_contents(db, if id == 0 { None } else { Some(id) }).await?)
        }
        "below_minimum" => rows(stock::below_minimum(db).await?),
        "recent_movements" => rows(stock::recent_movements(db, arg_i(a, "limit").unwrap_or(50)).await?),
        "list_packages" => {
            // family "" (packages without family) is a valid filter, arg_s drops it
            let family = a.get("family").and_then(|v| v.as_str());
            rows(misc::packages(db, arg_s(a, "query").as_deref(), family).await?)
        }
        "list_package_families" => serde_json::to_value(misc::package_families(db).await?)?,
        "set_package_family" => {
            let list = a.get("package_ids").and_then(|v| v.as_array()).ok_or_else(|| domain::invalid("package_ids: Liste von Gehäusenummern"))?;
            let ids = list
                .iter()
                .map(|x| x.as_i64().ok_or_else(|| domain::invalid(format!("package_ids: {x} ist keine Gehäusenummer"))))
                .collect::<Result<Vec<i64>>>()?;
            let family = a.get("family").and_then(|v| v.as_str()).ok_or_else(|| domain::invalid("Parameter family fehlt"))?;
            json!({"changed": misc::set_package_family(db, &actor, &ids, family).await?, "families": misc::package_families(db).await?})
        }
        "rename_package_family" => {
            let from = arg_s(a, "from").ok_or_else(|| domain::invalid("Parameter from fehlt"))?;
            let to = a.get("to").and_then(|v| v.as_str()).ok_or_else(|| domain::invalid("Parameter to fehlt"))?;
            json!({"changed": misc::rename_package_family(db, &actor, &from, to).await?, "families": misc::package_families(db).await?})
        }
        "list_addresses" => rows(misc::addresses(db, arg_s(a, "query").as_deref(), arg_s(a, "role").as_deref()).await?),
        "create_address" => {
            // Role flags not given stay unset (NULL), as in EleLa.
            let d = adr_data(a)?;
            if !matches!(d.get("bezeichnung"), Some(Value::Text(_))) {
                return Err(domain::invalid("Parameter name fehlt"));
            }
            check_adr_lengths(db, &d).await?;
            let id = misc::generic_save(db, &actor, "adr", None, d).await?;
            json!({"id": id, "address": misc::generic_get(db, "adr", id).await?})
        }
        "update_address" => {
            let id = need_i(a, "address_id")?;
            let d = adr_data(a)?;
            if d.is_empty() {
                return Err(domain::invalid("Keine Felder zum Ändern angegeben"));
            }
            check_adr_lengths(db, &d).await?;
            if crate::db::crud::get(db, "adr", id).await?.is_none() {
                return Err(domain::not_found(format!("Adresse #{id} nicht gefunden")));
            }
            misc::generic_save(db, &actor, "adr", Some(id), d).await?;
            json!({"id": id, "address": misc::generic_get(db, "adr", id).await?})
        }
        "codes" => codes::all(),
        "book_stock" => serde_json::to_value(
            stock::book(
                db,
                &actor,
                &stock::Booking {
                    bauteilkiste_id: arg_i(a, "bauteilkiste_id"),
                    variante_id: arg_i(a, "variant_id"),
                    kiste_id: arg_i(a, "box_id"),
                    delta: need_f(a, "quantity")?,
                    reason: Some(arg_s(a, "reason").unwrap_or_else(|| "KI-Buchung".into())),
                    projekt_id: arg_i(a, "project_id"),
                    anlegen: true,
                    ..Default::default()
                },
            )
            .await?,
        )?,
        "set_stock_count" => serde_json::to_value(
            stock::set_count(db, &actor, need_i(a, "bauteilkiste_id")?, need_f(a, "quantity")?, arg_s(a, "reason")).await?,
        )?,
        "transfer_stock" => {
            let (x, y) = stock::transfer(
                db,
                &actor,
                need_i(a, "from_bauteilkiste_id")?,
                need_i(a, "to_box_id")?,
                need_f(a, "quantity")?,
                arg_s(a, "to_compartment"),
            )
            .await?;
            json!({"from": x, "to": y})
        }
        "create_part" => {
            let mut d = field_data(db, "bauteil", PART_FIELDS, a).await?;
            let photo = d.shift_remove("foto_id");
            check_photo(db, "part", None, &photo).await?;
            let id = parts::create_part(db, &actor, d).await?;
            apply_photo_created(db, &actor, "part", id, photo).await?;
            json!({"id": id})
        }
        "update_part" => {
            let id = need_i(a, "part_id")?;
            let mut d = field_data(db, "bauteil", PART_FIELDS, a).await?;
            let photo = d.shift_remove("foto_id");
            if d.is_empty() && photo.is_none() {
                return Err(domain::invalid("Keine Felder zum Ändern angegeben"));
            }
            if crate::db::crud::get(db, "bauteil", id).await?.is_none() {
                return Err(domain::not_found(format!("Bauteil #{id} nicht gefunden")));
            }
            check_photo(db, "part", Some(id), &photo).await?;
            if !d.is_empty() {
                parts::update_part(db, &actor, id, d).await?;
            }
            apply_photo(db, &actor, "part", id, photo).await?;
            json!({"id": id, "part": crate::db::crud::get(db, "bauteil", id).await?})
        }
        "create_variant" => {
            let mut d = field_data(db, "bauteilvariante", VARIANT_FIELDS, a).await?;
            let photo = d.shift_remove("foto_id");
            d.insert("bauteil_id".into(), Value::Int(need_i(a, "part_id")?));
            if let Some(i) = arg_i(a, "box_id") {
                d.insert("kiste_id".into(), Value::Int(i));
            }
            for (k, col) in [("quantity", "menge"), ("min_quantity", "menge_min")] {
                if let Some(f) = arg_f(a, k) {
                    d.insert(col.into(), Value::Float(f));
                }
            }
            check_photo(db, "variant", None, &photo).await?;
            let id = parts::create_variant(db, &actor, d).await?;
            apply_photo_created(db, &actor, "variant", id, photo).await?;
            json!({"id": id})
        }
        "update_variant" => {
            let id = need_i(a, "variant_id")?;
            let mut d = field_data(db, "bauteilvariante", VARIANT_FIELDS, a).await?;
            let photo = d.shift_remove("foto_id");
            if d.is_empty() && photo.is_none() {
                return Err(domain::invalid("Keine Felder zum Ändern angegeben"));
            }
            if crate::db::crud::get(db, "bauteilvariante", id).await?.is_none() {
                return Err(domain::not_found(format!("Variante #{id} nicht gefunden")));
            }
            check_photo(db, "variant", Some(id), &photo).await?;
            if !d.is_empty() {
                parts::update_variant(db, &actor, id, d).await?;
            }
            apply_photo(db, &actor, "variant", id, photo).await?;
            json!({"id": id, "variant": crate::db::crud::get(db, "bauteilvariante", id).await?})
        }
        "create_package" => {
            let mut d = field_data(db, "gehause", PACKAGE_FIELDS, a).await?;
            let photo = d.shift_remove("foto_id");
            check_photo(db, "package", None, &photo).await?;
            let id = misc::generic_save(db, &actor, "gehause", None, d).await?;
            apply_photo_created(db, &actor, "package", id, photo).await?;
            json!({"id": id, "package": misc::generic_get(db, "gehause", id).await?})
        }
        "update_package" => {
            let id = need_i(a, "package_id")?;
            let mut d = field_data(db, "gehause", PACKAGE_FIELDS, a).await?;
            let photo = d.shift_remove("foto_id");
            if d.is_empty() && photo.is_none() {
                return Err(domain::invalid("Keine Felder zum Ändern angegeben"));
            }
            if crate::db::crud::get(db, "gehause", id).await?.is_none() {
                return Err(domain::not_found(format!("Gehäuse #{id} nicht gefunden")));
            }
            check_photo(db, "package", Some(id), &photo).await?;
            if !d.is_empty() {
                misc::generic_save(db, &actor, "gehause", Some(id), d).await?;
            }
            apply_photo(db, &actor, "package", id, photo).await?;
            json!({"id": id, "package": misc::generic_get(db, "gehause", id).await?})
        }
        "add_photo" => {
            let kind = arg_s(a, "kind").ok_or_else(|| domain::invalid("Parameter kind fehlt"))?;
            let id = need_i(a, "id")?;
            domain::photos::kind(&kind)?;
            let (bytes, file) = photo_source(st, a).await?;
            let p = domain::photos::NewPhoto { bytes, name: arg_s(a, "name"), file, main: arg_b(a, "main") };
            let fid = domain::photos::add(db, &actor, &kind, id, p).await?;
            json!({"photo_id": fid, "photos": rows(domain::photos::list(db, &kind, id).await?)})
        }
        "list_photos" => {
            let kind = arg_s(a, "kind").ok_or_else(|| domain::invalid("Parameter kind fehlt"))?;
            rows(domain::photos::list(db, &kind, need_i(a, "id")?).await?)
        }
        "set_photo" => {
            let kind = arg_s(a, "kind").ok_or_else(|| domain::invalid("Parameter kind fehlt"))?;
            let id = need_i(a, "id")?;
            let photo = match a.get("photo_id") {
                None => return Err(domain::invalid("Parameter photo_id fehlt (null entfernt das Hauptbild)")),
                Some(J::Null) => None,
                Some(_) => Some(need_i(a, "photo_id")?),
            };
            domain::photos::assign(db, &actor, &kind, id, photo).await?;
            json!({"id": id, "photos": rows(domain::photos::list(db, &kind, id).await?)})
        }
        "delete_photo" => {
            let id = need_i(a, "photo_id")?;
            domain::photos::delete(db, &actor, id).await?;
            json!({"deleted": id})
        }
        "add_supplier_offer" => {
            let vid = need_i(a, "variant_id")?;
            let v = crate::db::crud::get(db, "bauteilvariante", vid)
                .await?
                .ok_or_else(|| domain::not_found(format!("Variante #{vid} nicht gefunden")))?;
            let mut d = crate::data! {
                "bauteil_id" => crate::db::RowExt::int(&v, "bauteil_id"),
                "bauteilvariante_id" => vid,
                "adr_id" => need_i(a, "supplier_id")?,
            };
            if let Some(s) = arg_s(a, "order_no") {
                d.insert("bestellnr".into(), Value::Text(s));
            }
            for (k, col) in [("unit_price", "epreis"), ("pack_size", "vpemenge"), ("from_quantity", "epmenge")] {
                if let Some(f) = arg_f(a, k) {
                    d.insert(col.into(), Value::Float(f));
                }
            }
            json!({"id": parts::upsert_supplier(db, &actor, None, d).await?})
        }
        "list_orders" => rows(
            orders::list(
                db,
                &orders::OrderFilter {
                    archiv: arg_b(a, "archive"),
                    status: a.get("status").and_then(|s| s.as_array()).map(|s| s.iter().filter_map(|x| x.as_i64()).collect()),
                    lieferant_id: arg_i(a, "supplier_id"),
                    projekt_id: arg_i(a, "project_id"),
                    q: arg_s(a, "query"),
                    limit: Some(500),
                },
            )
            .await?,
        ),
        "create_order" => serde_json::to_value(
            orders::create(
                db,
                &actor,
                &orders::NewOrder {
                    variante_id: need_i(a, "variant_id")?,
                    quantity: arg_f(a, "quantity"),
                    projekt_id: arg_i(a, "project_id"),
                    lieferant_id: arg_i(a, "supplier_id"),
                    bemerkung: arg_s(a, "note"),
                    allow_duplicate: arg_b(a, "allow_duplicate").unwrap_or(false),
                    ..Default::default()
                },
            )
            .await?,
        )?,
        "set_order_status" => {
            orders::set_status(db, &actor, need_i(a, "order_id")?, need_i(a, "status")?).await?;
            json!({"ok": true})
        }
        "receive_order" => serde_json::to_value(
            orders::receive(
                db,
                &actor,
                need_i(a, "order_id")?,
                &orders::Receive {
                    menge: arg_f(a, "quantity"),
                    bauteilkiste_id: arg_i(a, "bauteilkiste_id"),
                    kiste_id: arg_i(a, "box_id"),
                },
            )
            .await?,
        )?,
        "list_projects" => rows(projects::list(db, arg_s(a, "query").as_deref()).await?),
        "get_project" => serde_json::to_value(projects::detail(db, need_i(a, "project_id")?).await?)?,
        "project_files" => {
            if !st.files.enabled() {
                return Err(domain::conflict("Dateizugriff ist nicht eingerichtet (Server mit --doc-root starten)"));
            }
            let d = projects::detail(db, need_i(a, "project_id")?).await?;
            let folder = d.projekt.text("handbuch").filter(|h| !h.trim().is_empty())
                .ok_or_else(|| domain::invalid("Für dieses Projekt ist kein Projektordner eingetragen"))?;
            let dir = crate::api::resolve_blocking(st, &folder).await?.filter(|p| p.is_dir())
                .ok_or_else(|| domain::not_found(format!("Projektordner {folder} nicht gefunden oder nicht freigegeben")))?;
            let kind = arg_s(a, "kind");
            let fa = st.files.clone();
            let d2 = dir.clone();
            let found = tokio::task::spawn_blocking(move || crate::files::find_files(&fa, &d2, 6, 5000)).await?;
            let files: Vec<J> = found
                .into_iter()
                .filter_map(|(f, m)| {
                    let name = f.file_name()?.to_string_lossy().into_owned();
                    let k = crate::files::classify(&name);
                    if kind.as_deref().is_some_and(|w| w != k) {
                        return None;
                    }
                    Some(json!({"path": f.display().to_string(), "rel": f.strip_prefix(&dir).unwrap_or(&f).display().to_string(), "kind": k, "size": m.len()}))
                })
                .collect();
            json!({"folder": dir.display().to_string(), "files": files})
        }
        "read_file" => {
            let path = arg_s(a, "path").ok_or_else(|| domain::invalid("path fehlt"))?;
            let p = crate::api::resolve_blocking(st, &path).await?.filter(|p| p.is_file())
                .ok_or_else(|| domain::not_found("Datei nicht gefunden oder nicht freigegeben"))?;
            let len = tokio::fs::metadata(&p).await?.len();
            if len > 512 * 1024 {
                return Err(domain::invalid(format!("Datei ist zu groß ({} KiB, max. 512 KiB)", len / 1024)));
            }
            let bytes = tokio::fs::read(&p).await?;
            let text = String::from_utf8(bytes).map_err(|_| domain::invalid("Binärdatei – Inhalt nur über die GUI abrufbar"))?;
            json!({"path": p.display().to_string(), "kind": crate::files::classify(&p.to_string_lossy()), "content": text})
        }
        "project_summary" => serde_json::to_value(projects::summary(db, need_i(a, "project_id")?, arg_f(a, "quantity").unwrap_or(1.0)).await?)?,
        "project_availability" => serde_json::to_value(
            projects::availability(db, need_i(a, "project_id")?, arg_f(a, "quantity").unwrap_or(1.0)).await?,
        )?,
        "produce_project" => serde_json::to_value(
            projects::produce(db, &actor, need_i(a, "project_id")?, need_f(a, "quantity")?, arg_b(a, "use_related").unwrap_or(false)).await?,
        )?,
        "order_missing" => json!({"created": projects::order_missing(db, &actor, need_i(a, "project_id")?, need_f(a, "quantity")?).await?}),
        "import_bom" => {
            let mut b = projects::BomImport {
                csv: arg_s(a, "csv").unwrap_or_default(),
                replace: arg_b(a, "replace").unwrap_or(false),
                dry_run: arg_b(a, "dry_run").unwrap_or(true),
                schematic: arg_s(a, "schematic"),
                ..Default::default()
            };
            let warnings = crate::api::schematic_rows(st, &mut b).await?;
            if b.rows.is_none() && b.csv.trim().is_empty() {
                return Err(domain::invalid("csv oder schematic angeben"));
            }
            let mut r = projects::import_bom(db, &actor, need_i(a, "project_id")?, &b).await?;
            r.warnings = warnings;
            serde_json::to_value(r)?
        }
        "link_cad_file" => {
            let path = arg_s(a, "path").ok_or_else(|| domain::invalid("Parameter path fehlt"))?;
            json!({"id": domain::cadfiles::link(db, &actor, need_i(a, "variant_id")?, &path, arg_s(a, "bemerkung").as_deref()).await?})
        }
        "unlink_cad_file" => {
            domain::cadfiles::unlink(db, &actor, need_i(a, "id")?).await?;
            json!({"ok": true})
        }
        "audit_trail" => rows(misc::audit(db, arg_s(a, "table").as_deref(), arg_i(a, "row_id"), arg_i(a, "limit").unwrap_or(50)).await?),
        _ => return Err(anyhow!("Unbekanntes Werkzeug: {name}")),
    };
    Ok(v)
}

/// Handles one JSON-RPC message. Returns None for notifications.
pub async fn handle(st: &Shared, msg: &J) -> Option<J> {
    handle_in(st, &Session::default(), msg).await
}

/// [`handle`] within a client session.
pub async fn handle_in(st: &Shared, sess: &Session, msg: &J) -> Option<J> {
    let id = msg.get("id").cloned();
    let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let params = msg.get("params").cloned().unwrap_or(json!({}));
    if id.is_none() {
        return None; // notification (e.g. notifications/initialized)
    }
    let result: Result<J, (i64, String)> = match method {
        "initialize" => {
            let pv = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2025-06-18")
                .to_string();
            Ok(json!({
                "protocolVersion": pv,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "elager", "title": "ElageR Lagerverwaltung", "version": env!("CARGO_PKG_VERSION")},
                "instructions": SERVER_INSTRUCTIONS,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => {
            let ro = sess.readonly(st);
            Ok(json!({"tools": tools().into_iter().filter(|t| !ro || t.read_only).map(|t| json!({
                "name": t.name,
                "description": t.description,
                "inputSchema": (t.schema)(),
                "annotations": {"readOnlyHint": t.read_only, "destructiveHint": t.destructive, "openWorldHint": false},
            })).collect::<Vec<_>>()}))
        }
        "tools/call" => {
            let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match call_tool(st, sess, name, &args).await {
                Ok(v) => Ok(json!({
                    "content": [{"type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default()}],
                    "isError": false,
                })),
                // Tool errors are results, so the model can read and react to them.
                Err(e) => Ok(json!({"content": [{"type": "text", "text": format!("Fehler: {:#}", crate::db::user_error(e))}], "isError": true})),
            }
        }
        "resources/list" => Ok(json!({"resources": []})),
        "prompts/list" => Ok(json!({"prompts": []})),
        _ => Err((-32601, format!("Method not found: {method}"))),
    };
    Some(match result {
        Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
        Err((code, m)) => json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": m}}),
    })
}

pub async fn http_handler(State(st): State<Shared>, headers: HeaderMap, raw: axum::body::Bytes) -> Response {
    // token first: a client without it does not get up to 16 MiB parsed
    if !check_token(&st, &headers) {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": "Anmeldung erforderlich (Bearer-Token)"}))).into_response();
    }
    let body: J = match serde_json::from_slice(&raw) {
        Ok(b) => b,
        Err(e) => {
            return (StatusCode::BAD_REQUEST, Json(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {e}")}})))
                .into_response()
        }
    };
    match &body {
        J::Array(batch) => {
            let mut out = Vec::new();
            for m in batch {
                if let Some(r) = handle(&st, m).await {
                    out.push(r);
                }
            }
            if out.is_empty() {
                StatusCode::ACCEPTED.into_response()
            } else {
                Json(J::Array(out)).into_response()
            }
        }
        m => match handle(&st, m).await {
            Some(r) => Json(r).into_response(),
            None => StatusCode::ACCEPTED.into_response(),
        },
    }
}

/// No server-initiated stream is offered.
pub async fn http_get() -> Response {
    StatusCode::METHOD_NOT_ALLOWED.into_response()
}

/// Longest accepted message line (stdio, IPC).
pub const LINE_LIMIT: u64 = 64 * 1024 * 1024;

/// stdio transport: one JSON-RPC message per line.
pub async fn run_stdio(st: Shared) -> Result<()> {
    serve_lines(&st, &Session::default(), tokio::io::BufReader::new(tokio::io::stdin()), tokio::io::stdout()).await
}

/// Line-framed JSON-RPC over any stream (stdio, IPC): one message per line.
pub async fn serve_lines<R, W>(st: &Shared, sess: &Session, mut r: R, mut out: W) -> Result<()>
where
    R: tokio::io::AsyncBufRead + Unpin,
    W: tokio::io::AsyncWrite + Unpin,
{
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = (&mut r).take(LINE_LIMIT).read_until(b'\n', &mut buf).await?;
        if n == 0 {
            break;
        }
        if buf.last() != Some(&b'\n') && n as u64 >= LINE_LIMIT {
            anyhow::bail!("MCP-Nachricht länger als {} MB – Verbindung beendet", LINE_LIMIT >> 20);
        }
        let line = String::from_utf8_lossy(&buf);
        if line.trim().is_empty() {
            continue;
        }
        let resp = match serde_json::from_str::<J>(&line) {
            // JSON-RPC 2.0: an empty batch is an invalid request
            Ok(J::Array(batch)) if batch.is_empty() => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32600, "message": "Invalid Request: leeres Batch"}})),
            Ok(J::Array(batch)) => {
                let mut res = Vec::new();
                for m in &batch {
                    res.extend(handle_in(st, sess, m).await);
                }
                (!res.is_empty()).then_some(J::Array(res))
            }
            Ok(m) => handle_in(st, sess, &m).await,
            Err(e) => Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": format!("Parse error: {e}")}})),
        };
        if let Some(r) = resp {
            out.write_all(r.to_string().as_bytes()).await?;
            out.write_all(b"\n").await?;
            out.flush().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::AppState;
    use std::sync::Arc;

    fn state(db: crate::db::Db, ai_readonly: bool) -> Shared {
        Arc::new(AppState {
            db,
            loopback_only: true,
            ini_path: None,
            files: Default::default(),
            default_user: "tester".into(),
            ai_user: "KI-Test".into(),
            ai_readonly,
            token: None,
            read_token: "x".into(),
            elager_ini: std::path::PathBuf::from("/nonexistent/ElageR.ini"),
            settings_locked: None,
        })
    }

    /// Calls a tool through JSON-RPC; returns (isError, parsed or raw text).
    async fn call(st: &Shared, name: &str, args: J) -> (bool, J) {
        let r = handle(st, &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": args}}))
            .await
            .unwrap();
        let res = &r["result"];
        let text = res["content"][0]["text"].as_str().unwrap().to_string();
        (res["isError"].as_bool().unwrap(), serde_json::from_str(&text).unwrap_or(J::String(text)))
    }

    #[tokio::test]
    async fn create_and_update_address_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let st = state(crate::db::test_db(dir.path()).await, false);

        let (err, v) = call(&st, "create_address", json!({"name": "Würth Elektronik", "city": "Waldenburg", "manufacturer": true, "discount": 5})).await;
        assert!(!err, "{v}");
        let id = v["id"].as_i64().unwrap();
        assert_eq!(v["address"]["hersteller"], json!(1));
        assert_eq!(v["address"]["lieferant"], J::Null);
        assert_eq!(v["address"]["ort"], json!("Waldenburg"));

        st.db.execute_raw(&format!("UPDATE adr SET Passwort = 'geheim', IBAN = 'DE00' WHERE ID = {id}")).await.unwrap();
        let (err, v) = call(&st, "update_address", json!({"address_id": id, "phone": "+49 7942 945-0", "city": "", "supplier": true})).await;
        assert!(!err, "{v}");
        assert_eq!(v["address"]["telefon"], json!("+49 7942 945-0"));
        assert_eq!(v["address"]["ort"], J::Null);
        assert_eq!(v["address"]["lieferant"], json!(1));
        assert!(v["address"].get("passwort").is_none() && v["address"].get("iban").is_none());
        let raw = crate::db::crud::get(&st.db, "adr", id).await.unwrap().unwrap();
        assert_eq!(raw.text("passwort").as_deref(), Some("geheim"));

        // Listed, journaled under the AI user.
        let (_, l) = call(&st, "list_addresses", json!({"role": "hersteller"})).await;
        assert_eq!(l.as_array().unwrap().len(), 1);
        let a = misc::audit(&st.db, Some("adr"), Some(id), 10).await.unwrap();
        // (the raw test UPDATE above shows up as "extern")
        let ai: Vec<_> = a.iter().filter(|r| r.text("username").as_deref() == Some("KI-Test")).collect();
        assert_eq!(ai.len(), 2, "insert + update by the AI user: {a:?}");

        // German errors: missing name, duplicate, unknown id.
        let (err, v) = call(&st, "create_address", json!({"city": "X"})).await;
        assert!(err && v.as_str().unwrap().contains("name fehlt"), "{v}");
        let (err, v) = call(&st, "create_address", json!({"name": "würth elektronik"})).await;
        assert!(err && v.as_str().unwrap().contains("existiert bereits"), "{v}");
        let (err, v) = call(&st, "update_address", json!({"address_id": 999, "city": "X"})).await;
        assert!(err && v.as_str().unwrap().contains("nicht gefunden"), "{v}");

        // Numbers for text fields and 1/0 for flags are taken; null clears numbers.
        let (err, v) = call(&st, "update_address", json!({"address_id": id, "zip": 74638, "customer": 1, "supplier": 0, "discount": null, "rating": 3})).await;
        assert!(!err, "{v}");
        assert_eq!(v["address"]["plz"], json!("74638"));
        assert_eq!(v["address"]["kunde"], json!(1));
        assert_eq!(v["address"]["lieferant"], json!(0));
        assert_eq!(v["address"]["rabatt"], J::Null);
        assert_eq!(v["address"]["bewertung"], json!(3));
        // Wrong types are refused with a German message, nothing changes.
        for (args, msg) in [
            (json!({"address_id": id, "supplier": "ja"}), "supplier muss true/false"),
            (json!({"address_id": id, "supplier": 2}), "supplier muss true/false"),
            (json!({"address_id": id, "city": ["X"]}), "city muss Text sein"),
            (json!({"address_id": id, "discount": "viel"}), "discount muss eine Zahl sein"),
            (json!({"address_id": id, "rating": 2.5}), "rating muss eine ganze Zahl sein"),
        ] {
            let (err, v) = call(&st, "update_address", args).await;
            assert!(err && v.as_str().unwrap().contains(msg), "{v}");
        }
        let raw = crate::db::crud::get(&st.db, "adr", id).await.unwrap().unwrap();
        assert_eq!(raw.int("lieferant"), Some(0));
    }

    /// Too long texts are refused per parameter name, before anything is written.
    #[tokio::test]
    async fn address_text_lengths() {
        let dir = tempfile::tempdir().unwrap();
        let st = state(crate::db::test_db(dir.path()).await, false);
        let (err, v) = call(&st, "create_address", json!({"name": "Lang", "email": "x".repeat(51)})).await;
        assert!(err && v.as_str().unwrap().contains("Parameter email: höchstens 50 Zeichen"), "{v}");
        let (err, v) = call(&st, "create_address", json!({"name": "Lang", "zip": "1".repeat(16)})).await;
        assert!(err && v.as_str().unwrap().contains("Parameter zip: höchstens 15 Zeichen"), "{v}");
        let (_, l) = call(&st, "list_addresses", json!({})).await;
        assert!(l.as_array().unwrap().is_empty(), "{l}");
        let (err, v) = call(&st, "create_address", json!({"name": "Lang", "website": "https://example.com/?q=<BESTELLNR>"})).await;
        assert!(!err, "{v}");
        let id = v["id"].as_i64().unwrap();
        let (err, v) = call(&st, "update_address", json!({"address_id": id, "name": "y".repeat(101)})).await;
        assert!(err && v.as_str().unwrap().contains("Parameter name: höchstens 100 Zeichen"), "{v}");
    }

    #[tokio::test]
    async fn address_tools_refused_when_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let st = state(crate::db::test_db(dir.path()).await, true);
        let (err, v) = call(&st, "create_address", json!({"name": "X"})).await;
        assert!(err && v.as_str().unwrap().contains("schreibgeschützt"), "{v}");
        let r = handle(&st, &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})).await.unwrap();
        let names: Vec<&str> = r["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(names.contains(&"list_addresses") && !names.contains(&"create_address") && !names.contains(&"update_address"));
    }

    /// Packages, part/variant updates and pictures, as the WaterCoolant session needed them.
    #[tokio::test]
    async fn packages_updates_and_photos() {
        use base64::Engine;
        let dir = tempfile::tempdir().unwrap();
        let st = state(crate::db::test_db(dir.path()).await, false);
        let actor = Actor::new("tester");
        let tt = misc::generic_save(&st.db, &actor, "tree_typ", None, crate::data! {"bezeichnung" => "Quarz"}).await.unwrap();

        let (err, v) = call(&st, "create_package", json!({"name": "DIP 8", "type": "DIP", "pins": 8, "pitch": 2.54, "smd": false, "library": "Package_DIP:DIP-8_W7.62mm"})).await;
        assert!(!err, "{v}");
        let pkg = v["id"].as_i64().unwrap();
        assert_eq!(v["package"]["pins"], 8);
        let (err, v) = call(&st, "create_package", json!({"name": "dip 8 "})).await;
        assert!(err && v.as_str().unwrap().contains("existiert bereits"), "{v}");
        let (err, v) = call(&st, "update_package", json!({"package_id": pkg, "norm_name": "MS-001", "pins": "acht"})).await;
        assert!(err && v.as_str().unwrap().contains("pins"), "{v}");
        let (err, v) = call(&st, "update_package", json!({"package_id": pkg, "norm_name": "MS-001", "name": null})).await;
        assert!(err, "name cannot be cleared: {v}");

        let (err, v) = call(&st, "create_part", json!({"name": "OSC 20.0000", "type_id": tt})).await;
        assert!(!err, "{v}");
        let part = v["id"].as_i64().unwrap();
        let (err, v) = call(&st, "create_variant", json!({"part_id": part, "name": "DIP 8", "package_id": 999})).await;
        assert!(err && v.as_str().unwrap().contains("Gehäuse #999"), "{v}");
        let (err, v) = call(&st, "create_variant", json!({"part_id": part, "name": "DIP 8", "package_id": pkg, "smd_marking": "X20"})).await;
        assert!(!err, "{v}");
        let var = v["id"].as_i64().unwrap();
        let (err, v) = call(&st, "update_variant", json!({"variant_id": var, "article_no": "XO-20", "unit_price": "1,25", "smd_marking": ""})).await;
        assert!(!err, "{v}");
        assert_eq!(v["variant"]["artikelnr"], "XO-20");
        assert_eq!(v["variant"]["epreis"], 1.25);
        assert!(v["variant"]["smd_text"].is_null());
        let (err, v) = call(&st, "update_part", json!({"part_id": part, "type_id": null})).await;
        assert!(err, "{v}");
        let (err, v) = call(&st, "update_part", json!({"part_id": part, "description": "Quarzoszillator 20 MHz"})).await;
        assert!(!err && v["part"]["beschreibung"] == "Quarzoszillator 20 MHz", "{v}");

        // pictures: data source, main picture, assignment to another row
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89\0\0\0\0IEND\xaeB`\x82";
        let b64 = base64::engine::general_purpose::STANDARD.encode(png);
        let (err, v) = call(&st, "add_photo", json!({"kind": "package", "id": pkg, "data": format!("data:image/png;base64,{b64}"), "name": "Draufsicht"})).await;
        assert!(!err, "{v}");
        let f1 = v["photo_id"].as_i64().unwrap();
        assert_eq!(v["photos"][0]["main"], true);
        let (err, v) = call(&st, "add_photo", json!({"kind": "package", "id": pkg})).await;
        assert!(err && v.as_str().unwrap().contains("Bildquelle"), "{v}");
        let (err, v) = call(&st, "add_photo", json!({"kind": "package", "id": pkg, "data": b64, "clipboard": true})).await;
        assert!(err && v.as_str().unwrap().contains("Nur eine"), "{v}");
        let (err, v) = call(&st, "add_photo", json!({"kind": "variant", "id": var, "data": "PHN2Zy8+"})).await;
        assert!(err && v.as_str().unwrap().contains("JPG, PNG"), "{v}");
        // a picture of another entry is copied, never shared
        let (err, v) = call(&st, "set_photo", json!({"kind": "variant", "id": var, "photo_id": f1})).await;
        assert!(!err, "{v}");
        let vf = v["photos"][0]["id"].as_i64().unwrap();
        assert_ne!(vf, f1);
        let (err, v) = call(&st, "update_part", json!({"part_id": part, "photo_id": f1})).await;
        assert!(!err, "{v}");
        let pf = v["part"]["foto_id"].as_i64().unwrap();
        assert!(pf != f1 && pf != vf, "{v}");
        let (_, v) = call(&st, "list_photos", json!({"kind": "package", "id": pkg})).await;
        assert_eq!(v.as_array().unwrap().len(), 1);
        let (err, v) = call(&st, "delete_photo", json!({"photo_id": f1})).await;
        assert!(!err, "{v}");
        let fid = |t: &'static str, id: i64| {
            let db = st.db.clone();
            async move { crate::db::crud::get(&db, t, id).await.unwrap().unwrap().int("foto_id") }
        };
        assert_eq!(fid("gehause", pkg).await, None);
        assert_eq!(fid("bauteilvariante", var).await, Some(vf), "the copy stays");
        assert_eq!(fid("bauteil", part).await, Some(pf));

        // a combined change does not stop halfway: removing a main picture that
        // still has further ones fails before the name is written
        let (err, v) = call(&st, "add_photo", json!({"kind": "part", "id": part, "data": b64})).await;
        assert!(!err, "{v}");
        let (err, v) = call(&st, "update_part", json!({"part_id": part, "name": "OSC neu", "photo_id": null})).await;
        assert!(err && v.as_str().unwrap().contains("weitere"), "{v}");
        let name = crate::db::crud::get(&st.db, "bauteil", part).await.unwrap().unwrap().text("bezeichnung");
        assert_eq!(name.as_deref(), Some("OSC 20.0000"));
        let (err, v) = call(&st, "create_part", json!({"name": "OSC 2", "type_id": tt, "photo_id": 99999})).await;
        assert!(err, "{v}");
        let (_, v) = call(&st, "list_parts", json!({"query": "OSC 2"})).await;
        assert!(!v.to_string().contains("OSC 2\""), "nothing created: {v}");

        // a main picture the row gave up is taken back, not copied
        let (err, v) = call(&st, "add_photo", json!({"kind": "package", "id": pkg, "data": b64})).await;
        assert!(!err, "{v}");
        let g1 = v["photo_id"].as_i64().unwrap();
        let (err, v) = call(&st, "set_photo", json!({"kind": "package", "id": pkg, "photo_id": null})).await;
        assert!(!err, "{v}");
        let (err, v) = call(&st, "set_photo", json!({"kind": "package", "id": pkg, "photo_id": g1})).await;
        assert!(!err, "{v}");
        assert_eq!(fid("gehause", pkg).await, Some(g1));
    }
}
