// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Generische, EleLa-konforme Schreiboperationen.
//!
//! Jeder Datensatz, den EleLa schreibt, trägt `IDGUID` (Delphi-GUID),
//! `IDGUIDT` (Änderungszeit als Delphi-`TDateTime`) und `AendDatum`. Diese
//! Felder pflegt ElageR hier genauso, damit EleLa die Datensätze nicht von
//! eigenen unterscheiden kann. Sind die ElageR-Trigger installiert, sichern
//! sie dasselbe zusätzlich auf Datenbankebene ab (auch für Fremdprogramme).

use super::value::{delphi_datetime, new_guid, now};
use super::{Backend, Db, Row, Tx, Value};
use anyhow::{anyhow, bail, Result};
use indexmap::IndexMap;

pub type Data = IndexMap<String, Value>;

/// Wandelt ein JSON-Objekt aus API/MCP in [`Data`] (Schlüssel klein geschrieben).
pub fn data_from_json(v: &serde_json::Value) -> Result<Data> {
    let obj = v.as_object().ok_or_else(|| anyhow!("JSON-Objekt erwartet"))?;
    Ok(obj
        .iter()
        .map(|(k, v)| (k.to_lowercase(), Value::from_json(v)))
        .collect())
}

/// Felder, die nie direkt vom Client gesetzt werden.
const MANAGED: &[&str] = &["id", "idguid", "idguidt", "aenddatum"];

fn check_ident(s: &str) -> Result<()> {
    if s.is_empty() || !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("Ungültiger Bezeichner: {s}");
    }
    Ok(())
}

/// Legt einen Datensatz an und liefert die neue ID.
pub async fn insert(tx: &mut Tx, table: &str, data: &Data) -> Result<i64> {
    check_ident(table)?;
    let ti = tx
        .schema
        .table(table)
        .ok_or_else(|| anyhow!("Tabelle {table} existiert nicht"))?
        .clone();
    let ts = now();
    let mut cols: Vec<String> = Vec::new();
    let mut vals: Vec<Value> = Vec::new();

    for (k, v) in data {
        if MANAGED.contains(&k.as_str()) {
            continue;
        }
        if let Some(c) = ti.col(k) {
            cols.push(c.name.clone());
            vals.push(super::schema::coerce(c.kind, v.clone()));
        }
    }
    if let Some(c) = ti.col("idguid") {
        cols.push(c.name.clone());
        vals.push(Value::Text(new_guid()));
    }
    if let Some(c) = ti.col("idguidt") {
        cols.push(c.name.clone());
        vals.push(Value::Float(delphi_datetime(ts)));
    }
    if let Some(c) = ti.col("aenddatum") {
        cols.push(c.name.clone());
        vals.push(super::schema::coerce(c.kind, Value::DateTime(ts)));
    }

    let id_col = ti.col("id").ok_or_else(|| anyhow!("Tabelle {table} hat keine ID-Spalte"))?.clone();
    let mut explicit_id = None;
    if !id_col.auto {
        // Keine automatische ID-Vergabe in dieser Datenbank: nächste freie ID
        // innerhalb der (sperrenden) Transaktion ermitteln.
        // Concurrent writers must not compute the same MAX+1: on PostgreSQL a
        // transaction-scoped advisory lock per table serialises them (an
        // uncommitted row is invisible to MAX), on MySQL the locking read of
        // the index end does; SQLite holds the write lock (`BEGIN IMMEDIATE`).
        let mut max_sql = format!("SELECT COALESCE(MAX({}), 0) + 1 AS n FROM {}", id_col.name, ti.name);
        match tx.backend {
            Backend::Postgres => {
                tx.execute(
                    "SELECT pg_advisory_xact_lock(hashtext('elager.id.' || ?))",
                    &[Value::Text(ti.name.to_lowercase())],
                )
                .await?;
            }
            Backend::MySql => max_sql.push_str(" FOR UPDATE"),
            Backend::Sqlite => {}
        }
        let next = tx
            .scalar(&max_sql, &[])
            .await?
            .as_i64()
            .unwrap_or(1);
        cols.insert(0, id_col.name.clone());
        vals.insert(0, Value::Int(next));
        explicit_id = Some(next);
    }

    let placeholders = vec!["?"; cols.len()].join(", ");
    let mut sql = format!("INSERT INTO {} ({}) VALUES ({})", ti.name, cols.join(", "), placeholders);
    if tx.backend == Backend::Postgres {
        sql.push_str(&format!(" RETURNING {}", id_col.name));
        let r = tx.query_one(&sql, &vals).await?;
        if let Some(id) = explicit_id {
            return Ok(id);
        }
        return r
            .and_then(|r| r.into_iter().next())
            .and_then(|(_, v)| v.as_i64())
            .ok_or_else(|| anyhow!("Keine ID von INSERT erhalten"));
    }
    let r = tx.execute(&sql, &vals).await?;
    if let Some(id) = explicit_id {
        return Ok(id);
    }
    r.last_insert_id.ok_or_else(|| anyhow!("Keine ID von INSERT erhalten"))
}

/// Ändert die übergebenen Felder eines Datensatzes.
pub async fn update(tx: &mut Tx, table: &str, id: i64, data: &Data) -> Result<u64> {
    check_ident(table)?;
    let ti = tx
        .schema
        .table(table)
        .ok_or_else(|| anyhow!("Tabelle {table} existiert nicht"))?
        .clone();
    let ts = now();
    let mut sets: Vec<String> = Vec::new();
    let mut vals: Vec<Value> = Vec::new();
    for (k, v) in data {
        if MANAGED.contains(&k.as_str()) {
            continue;
        }
        if let Some(c) = ti.col(k) {
            sets.push(format!("{} = ?", c.name));
            vals.push(super::schema::coerce(c.kind, v.clone()));
        }
    }
    if sets.is_empty() {
        return Ok(0);
    }
    if let Some(c) = ti.col("idguidt") {
        sets.push(format!("{} = ?", c.name));
        vals.push(Value::Float(delphi_datetime(ts)));
    }
    if let Some(c) = ti.col("aenddatum") {
        sets.push(format!("{} = ?", c.name));
        vals.push(super::schema::coerce(c.kind, Value::DateTime(ts)));
    }
    vals.push(Value::Int(id));
    let sql = format!("UPDATE {} SET {} WHERE ID = ?", ti.name, sets.join(", "));
    let r = tx.execute(&sql, &vals).await?;
    if r.rows_affected == 0 {
        bail!("{table} #{id} nicht gefunden");
    }
    Ok(r.rows_affected)
}

pub async fn delete(tx: &mut Tx, table: &str, id: i64) -> Result<u64> {
    check_ident(table)?;
    if !tx.schema.has_table(table) {
        bail!("Tabelle {table} existiert nicht");
    }
    let r = tx
        .execute(&format!("DELETE FROM {table} WHERE ID = ?"), &[Value::Int(id)])
        .await?;
    Ok(r.rows_affected)
}

pub async fn get(db: &Db, table: &str, id: i64) -> Result<Option<Row>> {
    check_ident(table)?;
    db.query_one(&format!("SELECT * FROM {table} WHERE ID = ?"), &[Value::Int(id)])
        .await
}

pub async fn get_tx(tx: &mut Tx, table: &str, id: i64) -> Result<Option<Row>> {
    check_ident(table)?;
    tx.query_one(&format!("SELECT * FROM {table} WHERE ID = ?"), &[Value::Int(id)])
        .await
}

/// Reads a record for a read → check → write sequence and locks it until the
/// end of the transaction (`FOR UPDATE` on PostgreSQL/MySQL, see
/// [`Tx::for_update`]).
pub async fn lock_row(tx: &mut Tx, table: &str, id: i64) -> Result<Option<Row>> {
    check_ident(table)?;
    let lock = tx.for_update();
    tx.query_one(&format!("SELECT * FROM {table} WHERE ID = ?{lock}"), &[Value::Int(id)])
        .await
}

/// Locks all records of `table` matching `cond`, in ID order (a fixed lock
/// order avoids deadlocks between transactions locking several rows).
pub async fn lock_where(tx: &mut Tx, table: &str, cond: &str, params: &[Value]) -> Result<Vec<Row>> {
    check_ident(table)?;
    let lock = tx.for_update();
    tx.query(&format!("SELECT * FROM {table} WHERE {cond} ORDER BY ID{lock}"), params)
        .await
}

/// Locks the given records of `table` in ascending ID order.
pub async fn lock_ids(tx: &mut Tx, table: &str, ids: &[i64]) -> Result<()> {
    let mut ids = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    for id in ids {
        lock_row(tx, table, id).await?;
    }
    Ok(())
}

/// Hilfsmakro zum Bauen von [`Data`]: `data!{"bezeichnung" => "x", "menge" => 3}`.
#[macro_export]
macro_rules! data {
    ($($k:expr => $v:expr),* $(,)?) => {{
        let mut d = $crate::db::crud::Data::new();
        $( d.insert($k.to_string(), $crate::db::Value::from($v)); )*
        d
    }};
}
