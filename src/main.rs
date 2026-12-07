// SPDX-FileCopyrightText: 2026 ElageR contributors
// SPDX-License-Identifier: AGPL-3.0-only

//! ElageR – platform-independent electronics inventory, drop-in compatible
//! with EleLa (MMVisual), with an AI interface (MCP).

mod api;
mod config;
mod daemon;
mod db;
mod domain;
mod files;
mod kicadapp;
mod mcp;
mod settings;
mod web;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Parser)]
#[command(name = "elager", version, about = "ElageR – Elektronik-Lagerverwaltung, drop-in kompatibel zu EleLa, mit KI-Schnittstelle (MCP)")]
struct Cli {
    /// ElageR's own settings file (default: ElageR.ini next to the program if present,
    /// else ~/.config/elager, macOS ~/Library/Application Support/ElageR, Windows %APPDATA%\ElageR).
    /// Command line and environment take precedence over it.
    #[arg(long, global = true, env = "ELAGER_CONFIG", value_name = "FILE")]
    config: Option<PathBuf>,
    /// Path to EleLa.ini (default: next to the program, then working directory).
    #[arg(long, global = true, env = "ELAGER_INI")]
    ini: Option<PathBuf>,
    /// Database URL, overrides EleLa.ini (sqlite://…, postgres://…, mysql://…).
    #[arg(long, global = true, env = "ELAGER_DB_URL")]
    db: Option<String>,
    /// Open the database read-only.
    #[arg(long, global = true)]
    readonly: bool,
    /// Directory whose files (project PDFs, datasheets) may be served; repeatable.
    /// Without it no file is delivered.
    #[arg(long = "doc-root", global = true, value_name = "DIR")]
    doc_root: Vec<PathBuf>,
    /// Translate EleLa paths, e.g. `\\PDC\Users=/mnt/pdc`; repeatable.
    #[arg(long = "path-map", global = true, value_name = "FROM=TO")]
    path_map: Vec<String>,
    /// MCP server on stdin/stdout only (same as the `mcp` command): never starts
    /// the HTTP server and never detaches. For Claude Code, Claude Desktop & co.
    #[arg(short = 'm', long = "mcp", global = true)]
    mcp: bool,
    /// Stay in the foreground (default for `serve`: run in the background, output to the log file).
    #[arg(short = 'f', long, global = true)]
    foreground: bool,
    /// Log file of the background server (default: ~/.local/state/elager/elager.log,
    /// macOS ~/Library/Logs/ElageR, Windows %LOCALAPPDATA%\ElageR).
    #[arg(long, global = true, value_name = "FILE", env = "ELAGER_LOG")]
    log: Option<PathBuf>,
    // Server and AI options are global, so their environment variables apply also to
    // plain `elager` and `elager --mcp` (no subcommand written).
    /// Address to listen on (serve; default 127.0.0.1:8484).
    #[arg(long, global = true, env = "ELAGER_BIND")]
    bind: Option<SocketAddr>,
    /// Do not open the browser (serve).
    #[arg(long, global = true)]
    no_browser: bool,
    /// Default user name for GUI requests (serve; default: OS user).
    #[arg(long, global = true, env = "ELAGER_USER")]
    user: Option<String>,
    /// Bearer token required for /api and /mcp (serve; recommended when binding to the network).
    #[arg(long, global = true, env = "ELAGER_TOKEN")]
    token: Option<String>,
    /// User name for changes made through the AI interface (default KI-Agent).
    #[arg(long, global = true, env = "ELAGER_AI_USER")]
    ai_user: Option<String>,
    /// AI interface may only read.
    #[arg(long, global = true)]
    ai_readonly: bool,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Start GUI server, REST API and MCP endpoint (default).
    Serve,
    /// MCP server on stdin/stdout (for Claude Desktop, Claude Code, …); same as -m/--mcp.
    Mcp,
    /// Database administration.
    Db {
        #[command(subcommand)]
        cmd: DbCmd,
    },
    /// Create a new, empty EleLa-compatible SQLite database.
    NewDb { path: PathBuf },
}

#[derive(Subcommand)]
enum DbCmd {
    /// Show connection, EleLa version and installed extension.
    Info,
    /// Print the DDL of the ElageR extension (triggers + audit).
    Ddl,
    /// Install the ElageR extension (timestamp/user triggers, audit table).
    Install,
    /// Remove the ElageR extension.
    Uninstall {
        /// Also drop the audit table.
        #[arg(long)]
        purge: bool,
    },
}

const DEFAULT_BIND: &str = "127.0.0.1:8484";

/// Ctrl-C, and on Unix also SIGTERM (`kill <pid>`, systemd stop).
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("Fehler: {e:#}");
        let code = if e.downcast_ref::<daemon::NoDatabase>().is_some() {
            daemon::EXIT_CONFIG
        } else if e.downcast_ref::<daemon::ForeignPort>().is_some() {
            daemon::EXIT_FOREIGN_PORT
        } else {
            1
        };
        std::process::exit(code);
    }
}

/// Database URL plus the EleLa.ini it came from (None with --db).
fn db_url(cli: &Cli) -> Result<(String, Option<String>)> {
    if let Some(u) = &cli.db {
        return Ok((u.clone(), None));
    }
    match config::find_ini(cli.ini.as_deref()) {
        Some(p) => {
            let url = config::EleLaIni::load(&p)?.db_url()?;
            // absolute() keeps plain Windows paths (canonicalize would give \\?\C:\…).
            let abs = std::path::absolute(&p).unwrap_or(p);
            Ok((url, Some(abs.display().to_string())))
        }
        None => Err(daemon::NoDatabase.into()),
    }
}

/// Fills in what neither command line nor environment set from the ElageR.ini.
fn apply_elager_ini(cli: &mut Cli, ini: &settings::ElagerIni) -> Result<()> {
    // relative paths in the ElageR.ini count from its own folder (portable install)
    let base = ini.path.parent().map(PathBuf::from).unwrap_or_default();
    let rel = |p: String| base.join(p);
    if cli.ini.is_none() {
        cli.ini = ini.get("EleLa", "Ini").map(rel);
    }
    if cli.doc_root.is_empty() {
        cli.doc_root = ini.list("Dateien", "DocRoot").into_iter().map(rel).collect();
    }
    if cli.path_map.is_empty() {
        cli.path_map = ini.list("Dateien", "PathMap");
    }
    cli.readonly |= ini.flag("Server", "Readonly");
    if cli.cmd.is_none() {
        cli.cmd = Some(Cmd::Serve);
    }
    if cli.bind.is_none() {
        cli.bind = Some(match ini.get("Server", "Bind") {
            Some(b) => b.parse().with_context(|| format!("{}: [Server] Bind={b} ist keine Adresse", ini.path.display()))?,
            None => DEFAULT_BIND.parse()?,
        });
    }
    if cli.user.is_none() {
        cli.user = ini.get("Server", "User");
    }
    if cli.token.is_none() {
        cli.token = ini.get("Server", "Token");
    }
    if cli.ai_user.is_none() {
        cli.ai_user = Some(ini.get("Server", "AiUser").unwrap_or_else(|| "KI-Agent".into()));
    }
    cli.ai_readonly |= ini.flag("Server", "AiReadonly");
    Ok(())
}

async fn run() -> Result<()> {
    let mut cli = Cli::parse();
    // only an explicit --readonly locks the settings files; Readonly=1 in the
    // ElageR.ini must stay switchable from the settings page
    let cli_readonly = cli.readonly;
    if cli.mcp {
        match &cli.cmd {
            None => cli.cmd = Some(Cmd::Mcp),
            Some(Cmd::Mcp) => {}
            Some(_) => bail!("-m/--mcp startet nur den MCP-Server über stdin/stdout und lässt sich nicht mit einem anderen Befehl kombinieren"),
        }
    }
    let elager_ini = settings::ElagerIni::load(settings::elager_ini_path(cli.config.as_deref()))?;
    apply_elager_ini(&mut cli, &elager_ini)?;
    // `serve` runs in the background unless -f/--foreground: start a detached copy and return.
    let serve_bind = match &cli.cmd {
        Some(Cmd::Serve) => cli.bind,
        _ => None,
    };
    if let Some(bind) = serve_bind {
        if !cli.foreground && !daemon::is_child() {
            return daemon::detach(bind, &cli.log.clone().unwrap_or_else(daemon::default_log), !cli.no_browser)
                .inspect_err(daemon::notify_failure);
        }
    }
    let log_file = cli.log.clone().unwrap_or_else(daemon::default_log);
    let stdio_mcp = matches!(cli.cmd, Some(Cmd::Mcp));
    // Logs go to stderr so the stdio MCP transport stays clean (and into the log file in the background).
    use std::io::IsTerminal;
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info,sqlx=warn".into()))
        .with_writer(std::io::stderr)
        .with_ansi(!stdio_mcp && std::io::stderr().is_terminal())
        .init();

    if let Some(Cmd::NewDb { path }) = &cli.cmd {
        return new_db(path).await;
    }

    let (url, ini_path) = db_url(&cli)?;
    if let (Some(Cmd::Serve), Some(bind)) = (&cli.cmd, cli.bind) {
        // before the database is opened: the server of another OS user is never
        // joined (exit 77), our own one means there is nothing to do. Foreground
        // (systemd unit, -f): otherwise the unit would restart in a loop.
        daemon::check_port_owner(bind)?;
        if daemon::elager_running(bind) {
            tracing::info!("ElageR läuft bereits auf {} – nichts zu tun", daemon::browser_url(bind));
            return Ok(());
        }
    }
    let files = files::FileAccess::new(&cli.doc_root, &cli.path_map)?;
    let db = db::Db::connect(db::ConnectOptions {
        url,
        readonly: cli.readonly,
        create: false,
    })
    .await?;
    {
        let s = db.schema().await;
        if !s.is_elela() {
            bail!("{} ist keine EleLa-Datenbank (Tabellen bauteil/bauteilvariante/kiste fehlen)", db.display_url);
        }
        tracing::info!(
            "Datenbank {} ({}) · EleLa {} · ElageR-Erweiterung {}",
            db.display_url,
            db.backend.name(),
            s.elela_version.as_deref().unwrap_or("?"),
            s.elager_ddl_version.map(|v| format!("v{v}")).unwrap_or_else(|| "nicht installiert".into())
        );
    }

    let settings_locked = cli_readonly.then(|| "Schreibgeschützter Betrieb (--readonly): Einstellungen nicht änderbar".to_string());
    match cli.cmd.expect("set by apply_elager_ini") {
        Cmd::Serve => {
            let (no_browser, user, ai_readonly, token) = (cli.no_browser, cli.user, cli.ai_readonly, cli.token);
            let bind = cli.bind.expect("set by apply_elager_ini");
            let ai_user = cli.ai_user.expect("set by apply_elager_ini");
            if !bind.ip().is_loopback() && token.is_none() {
                tracing::warn!("Server lauscht im Netzwerk ({bind}) ohne --token – jeder im Netz kann lesen und buchen");
            }
            let state = Arc::new(api::AppState {
                db,
                loopback_only: bind.ip().is_loopback(),
                ini_path: ini_path.clone(),
                files: files.clone(),
                default_user: user.unwrap_or_else(domain::os_user),
                ai_user,
                ai_readonly,
                token,
                elager_ini: elager_ini.path.clone(),
                settings_locked: settings_locked.clone(),
                read_token: uuid::Uuid::new_v4().simple().to_string(),
            });
            // No CORS: the GUI is served from the same origin; foreign pages get no access.
            let ddl_db = state.db.clone();
            let app = api::router(state);
            let listener = tokio::net::TcpListener::bind(bind)
                .await
                .with_context(|| format!("Port {bind} belegt?"))?;
            // Raise an installed older ElageR extension (v1/v2 → v3: table elager_cad,
            // path_hash, cleanup trigger), only here in the GUI server once it owns the
            // port, never with --readonly. A failure (e.g. missing rights, lock held
            // elsewhere) only disables the feature; the start never waits without limit.
            match tokio::time::timeout(std::time::Duration::from_secs(60), db::ddl::upgrade(&ddl_db)).await {
                Ok(Ok(Some(old))) => tracing::info!("ElageR-Erweiterung v{old} → v{} aktualisiert (Tabelle elager_cad)", db::ddl::DDL_VERSION),
                Ok(Ok(None)) => {}
                Ok(Err(e)) => tracing::warn!("ElageR-Erweiterung ließ sich nicht aktualisieren: {e:#}"),
                Err(_) => tracing::warn!("ElageR-Erweiterung: Aktualisierung nach 60 s abgebrochen, nächster Versuch beim nächsten Start"),
            }
            let url = daemon::browser_url(bind);
            tracing::info!("ElageR läuft: {url}  ·  MCP: {url}/mcp");
            if !no_browser {
                let _ = open::that_detached(&url);
            }
            axum::serve(listener, app).with_graceful_shutdown(shutdown_signal()).await?;
            if daemon::is_child() {
                daemon::remove_pid_file(&log_file);
            }
            tracing::info!("ElageR beendet");
        }
        Cmd::Mcp => {
            let ai_readonly = cli.ai_readonly;
            let ai_user = cli.ai_user.expect("set by apply_elager_ini");
            let state = Arc::new(api::AppState {
                db,
                loopback_only: true,
                ini_path: ini_path.clone(),
                files: files.clone(),
                default_user: ai_user.clone(),
                ai_user,
                ai_readonly,
                token: None,
                elager_ini: elager_ini.path.clone(),
                settings_locked: Some("MCP über stdio".into()),
                read_token: uuid::Uuid::new_v4().simple().to_string(),
            });
            mcp::run_stdio(state).await?;
        }
        Cmd::Db { cmd } => match cmd {
            DbCmd::Info => {
                let s = db.schema().await;
                println!("Datenbank:          {} ({})", db.display_url, db.backend.name());
                println!("EleLa-DB-Version:   {}", s.elela_version.as_deref().unwrap_or("?"));
                println!("Tabellen:           {}", s.tables.len());
                println!(
                    "ElageR-Erweiterung: {}",
                    s.elager_ddl_version.map(|v| format!("v{v} installiert")).unwrap_or_else(|| "nicht installiert".into())
                );
            }
            DbCmd::Ddl => {
                let s = db.schema().await;
                print!("{}", db::ddl::script(db.backend, &db::ddl::stamped_tables(&s)));
            }
            DbCmd::Install => {
                let n = db::ddl::install(&db).await?;
                println!("ElageR-Erweiterung v{} installiert: Trigger auf {n} Tabellen, Audit in elager_audit.", db::ddl::DDL_VERSION);
            }
            DbCmd::Uninstall { purge } => {
                db::ddl::uninstall(&db, purge).await?;
                println!("ElageR-Erweiterung entfernt{}.", if purge { " (inkl. Audit-Tabelle)" } else { "" });
            }
        },
        Cmd::NewDb { .. } => unreachable!(),
    }
    Ok(())
}

/// Reference schema of EleLa V4.2 (dumped from the EleLa demo database).
const ELELA_SCHEMA: &str = include_str!("../reference/elela_v4_schema_sqlite.sql");

async fn new_db(path: &std::path::Path) -> Result<()> {
    if path.exists() {
        bail!("{} existiert bereits", path.display());
    }
    let url = format!("sqlite://{}", path.display());
    let db = db::Db::connect(db::ConnectOptions { url, readonly: false, create: true }).await?;
    db.execute_raw(ELELA_SCHEMA).await?;
    // Parameters EleLa expects in a fresh database (values as in EleLa's demo DB).
    db.execute_raw(
        "INSERT INTO param (ParNr, ParName, ValText, ValInt) VALUES \
         (1, 'DB-Version', 'V4.2.23A04', NULL), (10, 'BarcodeFormat', '######', NULL), \
         (11, 'BestellAuftragFormat', 'EK######', 0), (12, 'ISO9001Konform', NULL, 0), \
         (13, 'RMANrFormat', 'RMA######', 0), (15, 'KVNrFormat', 'KV######', 0), \
         (16, 'ProjektAuftragFormat', 'P######', NULL), (14, 'DateFormat', NULL, NULL)",
    )
    .await?;
    println!("Neue EleLa-kompatible Datenbank angelegt: {}", path.display());
    Ok(())
}
