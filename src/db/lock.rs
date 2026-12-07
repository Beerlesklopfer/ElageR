// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! Local instance lock for SQLite databases: one ElageR process per database
//! file on this machine, whatever path (symlink, hard link, other run dir) it
//! is opened through. The lock is a file in ElageR's state dir named after the
//! device and inode of the database file; nothing is created next to the
//! database (that is EleLa's folder).
//!
//! PostgreSQL and MySQL need no lock here: one instance per database and per
//! port is ensured by the IPC endpoints (see `instance`), and the extension
//! upgrade is guarded in the database itself (see `guard`). Other databases
//! and other ports are never affected.

use anyhow::{Context, Result};

/// Held for the life of the process (None: nothing to lock).
pub struct DbLock {
    _file: Option<std::fs::File>,
}

/// Takes the local lock of the database at `url` (SQLite only).
pub fn acquire(url: &str, display_url: &str) -> Result<DbLock> {
    let none = DbLock { _file: None };
    let Some(file) = crate::instance::sqlite_file(url) else {
        return Ok(none); // other backend or in-memory
    };
    // a missing file is reported by the connect that follows
    let Ok(meta) = std::fs::metadata(&file) else {
        return Ok(none);
    };
    #[cfg(unix)]
    let key = {
        use std::os::unix::fs::MetadataExt;
        format!("sqlite-{:x}-{:x}", meta.dev(), meta.ino())
    };
    #[cfg(windows)]
    let key = {
        let _ = &meta;
        let p = std::fs::canonicalize(&file).unwrap_or(file.clone());
        format!("sqlite-{:016x}", crate::instance::fnv1a64(p.display().to_string().to_lowercase().as_bytes()))
    };
    let dir = crate::instance::lock_dir();
    crate::instance::ensure_private_dir(&dir).context("Sperrverzeichnis für SQLite-Datenbanken")?;
    let path = dir.join(format!("{key}.lock"));
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.share_mode(0); // exclusive while open
    }
    let busy = |f: &std::path::Path| {
        let who = std::fs::read_to_string(f).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        anyhow::anyhow!(
            "Die Datenbank {display_url} wird bereits von einem anderen ElageR-Prozess benutzt ({}; Sperre {}). \
             Es darf nur ein ElageR-Prozess je Datenbank laufen.",
            who.unwrap_or_else(|| "Halter unbekannt".into()),
            f.display()
        )
    };
    let f = match opts.open(&path) {
        Ok(f) => f,
        #[cfg(windows)]
        Err(e) if e.raw_os_error() == Some(32) => return Err(busy(&path)), // sharing violation
        Err(e) => return Err(e).with_context(|| format!("Sperrdatei {} nicht anlegbar", path.display())),
    };
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;
        // SAFETY: valid open file descriptor.
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let e = std::io::Error::last_os_error();
            if e.raw_os_error() == Some(libc::EWOULDBLOCK) {
                return Err(busy(&path));
            }
            return Err(e).with_context(|| format!("Sperre {} nicht setzbar", path.display()));
        }
    }
    {
        use std::io::{Seek, Write};
        let mut w = &f;
        let _ = w.set_len(0);
        let _ = w.seek(std::io::SeekFrom::Start(0));
        let _ = writeln!(
            w,
            "PID {}, Benutzer {}, seit {}, Datei {}",
            std::process::id(),
            crate::domain::os_user(),
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            file.display()
        );
    }
    Ok(DbLock { _file: Some(f) })
}
