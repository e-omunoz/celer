mod drivers;
mod entra;
#[cfg(test)]
mod engine_tests;
mod errlog;
mod export;
mod guard;
mod jdbc;
mod mcp;
mod mcp_app;
mod mcp_wsl;
mod migrate;
mod mongo;
mod variables;
mod model;
mod mssql;
mod mysql;
mod odbc;
mod odbc_driver;
mod postgres;
mod probe;
mod report;
mod secrets;
mod rowhistory;
mod session;
mod sheets;
mod sqlite;
mod ssh;
mod startup;
mod store;
mod update;
mod windows;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::Serialize;
use tauri::{Emitter, Manager, State};

use model::*;
use session::{Driver, SessionHandle, Sessions};
use store::{HistoryEntry, Store};

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// The area of a connection's errors in the local error log: the engine, and for Informix the protocol it uses.
fn driver_area(cfg: &ConnConfig) -> String {
    match cfg.kind {
        DbKind::Informix => format!("driver:informix-{}", informix_mode(cfg)),
        kind => format!("driver:{}", serde_json::to_value(kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()),
    }
}

/// A driver error goes to the local error log (errlog.rs, scrubbed there) and on to the window as it was.
fn log_driver<T>(app: &AppState, conn_id: &str, r: CmdResult<T>) -> CmdResult<T> {
    if let Err(e) = &r {
        let area = app.conn(conn_id).map(|cfg| driver_area(&cfg)).unwrap_or_else(|_| "driver".into());
        errlog::record(&area, e, "");
    }
    r
}

struct AppState {
    store: Store,
    conns: Mutex<Vec<ConnConfig>>,
    sessions: Sessions,
    /// Contraseñas de las conexiones borradas en esta ejecución, solo en memoria: «Deshacer» las devuelve.
    trash: Mutex<HashMap<String, String>>,
    /// Servidor MCP en modo vista previa (para que la interfaz muestre lo que vería la IA).
    mcp: mcp::McpServer,
    /// Un solo escritor a la vez de los ficheros que comparten las ventanas (ajustes, biblioteca).
    files: Mutex<()>,
    /// Running exports by export id: `cancel(export_id)` sets the flag, which the export polls between pages.
    exports: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl AppState {
    fn conn(&self, id: &str) -> CmdResult<ConnConfig> {
        self.conns
            .lock()
            .iter()
            .find(|c| c.id == id)
            .cloned()
            .ok_or_else(|| "Conexión no encontrada".to_string())
    }

    fn ibm_driver_setting(&self) -> Option<String> {
        ibm_driver_setting(&self.store)
    }

    fn make_connector(
        &self,
        cfg: ConnConfig,
    ) -> CmdResult<impl FnOnce() -> anyhow::Result<Box<dyn Driver>> + Send + 'static> {
        make_connector(&self.store, cfg)
    }
}

fn ibm_driver_setting(store: &Store) -> Option<String> {
    setting(store, "ibmDriverPath")
}

/// A text setting of settings.json (driver paths), when it is not empty.
fn setting(store: &Store, key: &str) -> Option<String> {
    // A plain read: setting a damaged file aside is for the interface's load, which tells the user.
    let settings: serde_json::Value = serde_json::from_str(&store.read("settings.json")?).ok()?;
    settings.get(key).and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.trim().is_empty())
}

/// The history retention of Ajustes › Historial, set at start before any window adds to the history.
fn apply_history_retention(store: &Store) {
    // A plain read, like `setting`: a damaged settings.json stays where it is for the interface's load, which sets it
    // aside and tells the user.
    let Some(settings) = store.read("settings.json").and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()) else {
        return;
    };
    let max = settings.get("historyMax").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    let days = settings.get("historyDays").and_then(|v| v.as_u64()).unwrap_or(0);
    if max > 0 || days > 0 {
        let _ = store.set_history_retention(if max > 0 { max } else { 5000 }, days);
    }
}

/// Informix: the protocol a connection really uses. "auto" takes the Client SDK when its ODBC driver is registered
/// and JDBC otherwise; connections saved before there was a choice (no mode) keep DRDA.
fn informix_mode(cfg: &ConnConfig) -> &'static str {
    match cfg.informix_mode.as_str() {
        "sqli" => "sqli",
        "jdbc" => "jdbc",
        "auto" if odbc::informix_odbc_drivers().iter().any(|d| d.eq_ignore_ascii_case(odbc::IFX_ODBC_DRIVER)) => "sqli",
        "auto" => "jdbc",
        _ => "drda",
    }
}

fn source_label(source: &str) -> &str {
    match source {
        "settings" => "Ajustes",
        "DBeaver" => "de DBeaver",
        "Celer" => "descargado por Celer",
        other => other,
    }
}

/// What Informix over JDBC runs on, or what is missing: `JDBC_SETUP:<java,jdbc>:` lets the interface offer to
/// download it.
fn jdbc_runtime(store: &Store) -> CmdResult<(jdbc::Runtime, String)> {
    if !jdbc::bridge_included() {
        return Err("JDBC_BRIDGE_MISSING: Esta compilación de Celer no incluye el puente JDBC (se compiló sin un JDK). Usa una versión publicada de Celer o elige otro protocolo.".into());
    }
    let javas = drivers::find_java(setting(store, "javaPath").as_deref(), &store.dir, false);
    let java = drivers::pick_java(&javas).cloned();
    let jdbc = drivers::find_jdbc(&drivers::INFORMIX_JDBC, setting(store, "informixJdbcPath").as_deref(), &store.dir).into_iter().next();
    match (java, jdbc) {
        (Some(java), Some(jdbc)) => {
            let jar = PathBuf::from(&jdbc.jars[0]).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let label = format!("Java {} ({}) · {jar} ({})", java.version, source_label(java.source), source_label(jdbc.source));
            let rt = jdbc::Runtime {
                java: PathBuf::from(&java.path),
                java_major: java.major,
                driver_class: drivers::INFORMIX_JDBC.class.into(),
                jars: jdbc.jars.iter().map(PathBuf::from).collect(),
                dir: store.dir.clone(),
            };
            Ok((rt, label))
        }
        (java, jdbc) => {
            let (mut missing, mut what) = (Vec::new(), Vec::new());
            if java.is_none() {
                missing.push("java");
                what.push(match javas.first() {
                    Some(old) => format!("Java {} o superior (el de {} es Java {})", drivers::JAVA_MIN, old.path, old.major),
                    None => format!("Java {} o superior", drivers::JAVA_MIN),
                });
            }
            if jdbc.is_none() {
                missing.push("jdbc");
                what.push("el driver JDBC de Informix".to_string());
            }
            Err(format!("JDBC_SETUP:{}: Para conectar por JDBC falta {}. Celer puede descargarlo.", missing.join(","), what.join(" y ")))
        }
    }
}

/// Prepara la conexión (contraseña del almacén, driver IBM/ODBC). La usan la interfaz y el
/// servidor MCP, que no tiene `State` de Tauri.
pub(crate) fn make_connector(
    store: &Store,
    cfg: ConnConfig,
) -> CmdResult<impl FnOnce() -> anyhow::Result<Box<dyn Driver>> + Send + 'static> {
    let connector = prepare(store, cfg)?.connector;
    Ok(move || connector())
}

/// Una conexión lista para abrirse, y para volver a abrirse si se corta: el conector, la vía por la que llega al
/// servidor («Probar conexión» la muestra) y la clave de su configuración en el pool genérico.
struct Prepared {
    connector: guard::Connector,
    route: String,
    /// "" si el motor no usa el pool genérico (SQL Server lleva el suyo; SQLite abre al instante).
    key: String,
    kind: DbKind,
    /// The SSH tunnel the connection goes through, if it uses one.
    ssh: Option<Arc<ssh::Plan>>,
}

/// The SSH secrets the form left empty («sin cambios»): the saved ones.
fn fill_ssh_secrets(store: &Store, cfg: &mut ConnConfig) {
    if !cfg.ssh.active(cfg.kind) {
        return;
    }
    for account in SshConfig::ACCOUNTS {
        let id = cfg.id.clone();
        let slot = cfg.ssh.secret_mut(account);
        if slot.as_deref().is_none_or(str::is_empty) && !id.is_empty() {
            *slot = store.get_password(&ssh_account(&id, account));
        }
    }
}

fn prepare(store: &Store, mut cfg: ConnConfig) -> CmdResult<Prepared> {
    // Sin contraseña escrita (el diálogo manda "" para «sin cambios»), la guardada.
    if cfg.password.as_deref().is_none_or(str::is_empty) && !cfg.integrated_auth {
        cfg.password = store.get_password(&cfg.id).or(cfg.password);
    }
    fill_ssh_secrets(store, &mut cfg);
    let kind = cfg.kind;
    let mut route = String::new();
    let mut jdbc_rt: Option<jdbc::Runtime> = None;
    let odbc_lib = match kind {
        DbKind::Mssql | DbKind::Sqlite | DbKind::Postgres | DbKind::Mysql | DbKind::Mongo => None,
        DbKind::Informix => {
            let prefix = if cfg.informix_mode == "auto" { "Automático → " } else { "" };
            let mode = informix_mode(&cfg);
            cfg.informix_mode = mode.to_string();
            match mode {
                "drda" => {
                    if cfg.database.trim().is_empty() {
                        return Err("Por DRDA hay que indicar la base de datos: el driver IBM CLI no conecta sin ella.".into());
                    }
                    let dll = drivers::find_cli(ibm_driver_setting(store).as_deref(), &store.dir).ok_or_else(|| {
                        "IBM_DRIVER_MISSING: No se encontró el driver IBM Data Server (ODBC/CLI). Descárgalo desde Ajustes → Drivers.".to_string()
                    })?;
                    drivers::prepare_env(&dll);
                    drivers::use_cli_cfg_dir(&store.dir);
                    route = format!("{prefix}DRDA · IBM Data Server Driver (CLI)");
                    Some(dll.to_string_lossy().to_string())
                }
                "jdbc" => {
                    let (rt, label) = jdbc_runtime(store)?;
                    route = format!("{prefix}SQLI por JDBC · {label}");
                    jdbc_rt = Some(rt);
                    None
                }
                _ => {
                    route = format!("{prefix}SQLI · Informix Client SDK (ODBC)");
                    Some(odbc::system_manager().to_string())
                }
            }
        }
        DbKind::Odbc => Some(odbc::system_manager().to_string()),
    };
    // The startup script runs inside each driver, on every connection it opens; a read-only connection
    // refuses one that writes before connecting at all.
    startup::check(&cfg).map_err(err)?;
    // The tunnel's settings are checked now (the Informix protocol is already resolved: it decides the port).
    let tunnel = if cfg.ssh.active(kind) { Some(Arc::new(ssh::Plan::new(&cfg, &store.dir).map_err(err)?)) } else { None };
    if let Some(plan) = &tunnel {
        route = [route.as_str(), &format!("por {}", plan.label())].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
    }
    let key = match kind {
        DbKind::Mssql | DbKind::Sqlite => String::new(),
        _ => mssql::pool_key(&cfg),
    };
    let plan = tunnel.clone();
    let connector: guard::Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> {
        let mut cfg = cfg.clone();
        // Through SSH: the driver connects to the tunnel's local port (rebuilt here when its session dropped).
        let via = match &plan {
            Some(plan) => {
                let t = plan.tunnel()?;
                cfg.ssh.forwarded_to = t.target_label();
                cfg.ssh.tls_host = t.target_host();
                cfg.host = "127.0.0.1".into();
                cfg.port = Some(t.local_port);
                Some(t)
            }
            None => None,
        };
        let connected: anyhow::Result<Box<dyn Driver>> = (|| {
            Ok(match (kind, jdbc_rt.clone()) {
                (DbKind::Sqlite, _) => Box::new(sqlite::SqliteDriver::connect(cfg)?) as Box<dyn Driver>,
                (DbKind::Mssql, _) => Box::new(mssql::MssqlDriver::connect(cfg)?),
                (DbKind::Postgres, _) => Box::new(postgres::PostgresDriver::connect(cfg)?),
                (DbKind::Mysql, _) => Box::new(mysql::MysqlDriver::connect(cfg)?),
                (DbKind::Mongo, _) => Box::new(mongo::MongoDriver::connect(cfg)?),
                (DbKind::Informix, Some(rt)) => Box::new(jdbc::connect(cfg, rt)?),
                (DbKind::Informix | DbKind::Odbc, _) => {
                    let path = odbc_lib.clone().unwrap_or_else(|| odbc::system_manager().to_string());
                    Box::new(odbc_driver::OdbcDriver::connect(cfg, path)?)
                }
            })
        })();
        match (connected, via) {
            (Err(e), Some(t)) => Err(t.explain(e)),
            (result, _) => result,
        }
    });
    Ok(Prepared { connector, route, key, kind, ssh: tunnel })
}

/// Cierra las conexiones libres que dejaron las sesiones de una conexión guardada (al desconectarla, editarla o
/// borrarla): que no queden sesiones suyas abiertas en el servidor.
fn forget_free(conn_id: &str) {
    guard::pool_forget(conn_id);
    mssql::pool_forget(conn_id);
    // And its SSH tunnel, once no connection goes through it.
    ssh::forget(conn_id);
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ConnSummary {
    #[serde(flatten)]
    cfg: ConnConfig,
    has_password: bool,
    /// The SSH secrets kept in the credential store (the form shows «guardada» instead of asking again).
    #[serde(skip_serializing_if = "Option::is_none")]
    ssh_saved: Option<SshSaved>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SshSaved {
    password: bool,
    passphrase: bool,
    key: bool,
}

/// Las conexiones guardadas han cambiado: las demás ventanas las vuelven a leer (windows.ts).
fn connections_changed(window: &tauri::WebviewWindow) {
    let _ = window.emit("celer://shared", serde_json::json!({ "name": "connections", "from": window.label() }));
}

#[tauri::command]
fn list_connections(state: State<'_, Arc<AppState>>) -> Vec<ConnSummary> {
    let saved = |c: &ConnConfig, account: &str| state.store.get_password(&ssh_account(&c.id, account)).is_some();
    state
        .conns
        .lock()
        .iter()
        .cloned()
        .map(|c| ConnSummary {
            has_password: c.save_password && state.store.get_password(&c.id).is_some(),
            ssh_saved: c.ssh.enabled.then(|| SshSaved { password: saved(&c, "ssh-password"), passphrase: saved(&c, "ssh-passphrase"), key: saved(&c, "ssh-key") }),
            cfg: c,
        })
        .collect()
}

/// What went wrong reading connections.json at start (set aside, locked, entries kept), told once.
#[tauri::command]
fn connections_problem(state: State<'_, Arc<AppState>>) -> Option<String> {
    state.store.connections_problem()
}

#[tauri::command]
fn save_connection(window: tauri::WebviewWindow, state: State<'_, Arc<AppState>>, cfg: ConnConfig) -> CmdResult<ConnConfig> {
    let saved = save_cfg(&state, cfg)?;
    connections_changed(&window);
    Ok(saved)
}

fn save_cfg(app: &AppState, mut cfg: ConnConfig) -> CmdResult<ConnConfig> {
    if cfg.id.is_empty() {
        cfg.id = uuid::Uuid::new_v4().to_string();
    }
    // A PWD= typed into the ODBC string or "Parámetros extra" goes to the credential store like the field's.
    cfg.take_inline_password();
    cfg.normalize_environment();
    if cfg.save_password {
        if let Some(p) = cfg.password.as_ref().filter(|p| !p.is_empty()) {
            app.store.set_password(&cfg.id, p).map_err(err)?;
        }
    } else {
        app.store.delete_password(&cfg.id);
    }
    cfg.password = None;
    save_ssh_secrets(app, &mut cfg)?;
    let mut conns = app.conns.lock();
    match conns.iter_mut().find(|c| c.id == cfg.id) {
        Some(c) => {
            // Las conexiones libres de la configuración anterior ya no sirven.
            forget_free(&cfg.id);
            *c = cfg.clone();
        }
        None => conns.push(cfg.clone()),
    }
    app.store.save_connections(&conns).map_err(err)?;
    Ok(cfg)
}

/// The SSH password, key passphrase and pasted key go to the credential store (never to connections.json); the ones
/// the authentication method no longer uses are deleted. An empty one is «sin cambios».
fn save_ssh_secrets(app: &AppState, cfg: &mut ConnConfig) -> CmdResult<()> {
    let had_ssh = app.conns.lock().iter().any(|c| c.id == cfg.id && !c.ssh.is_unset());
    for account in SshConfig::ACCOUNTS {
        let name = ssh_account(&cfg.id, account);
        let value = cfg.ssh.secret_mut(account).take().filter(|v| !v.is_empty());
        if cfg.ssh.uses(account) {
            if let Some(value) = value {
                app.store.set_password(&name, &value).map_err(err)?;
            }
        } else if had_ssh || !cfg.ssh.is_unset() {
            app.store.delete_password(&name);
        }
    }
    cfg.ssh = cfg.ssh.without_secrets();
    Ok(())
}

/// Connections saved by earlier versions with a `PWD=` in the ODBC string or "Parámetros extra": the password goes to
/// the credential store and out of connections.json. One the store does not take is left as it was.
fn move_inline_passwords(store: &Store, conns: &mut [ConnConfig]) {
    let mut moved = false;
    for c in conns.iter_mut().filter(|c| c.save_password) {
        let mut copy = c.clone();
        if copy.take_inline_password() {
            if let Some(p) = copy.password.take() {
                if store.set_password(&c.id, &p).is_ok() {
                    *c = copy;
                    moved = true;
                }
            }
        }
    }
    if moved {
        let _ = store.save_connections(conns);
    }
}

/// «Deshacer» un borrado: la conexión vuelve con su id y con la contraseña (y los secretos SSH) que tenía guardados.
#[tauri::command]
fn restore_connection(window: tauri::WebviewWindow, state: State<'_, Arc<AppState>>, mut cfg: ConnConfig) -> CmdResult<ConnConfig> {
    {
        let mut trash = state.trash.lock();
        let kept = trash.remove(&cfg.id);
        if cfg.password.as_deref().is_none_or(str::is_empty) {
            cfg.password = kept;
        }
        for account in SshConfig::ACCOUNTS {
            let kept = trash.remove(&ssh_account(&cfg.id, account));
            let slot = cfg.ssh.secret_mut(account);
            if slot.as_deref().is_none_or(str::is_empty) {
                *slot = kept;
            }
        }
    }
    let saved = save_cfg(&state, cfg)?;
    connections_changed(&window);
    Ok(saved)
}

/// Una copia de una conexión guardada, con otro id y otro nombre y con su contraseña y sus secretos SSH guardados.
#[tauri::command]
fn duplicate_connection(window: tauri::WebviewWindow, state: State<'_, Arc<AppState>>, id: String, name: String) -> CmdResult<ConnConfig> {
    let mut cfg = state.conn(&id)?;
    cfg.password = if cfg.save_password { state.store.get_password(&id) } else { None };
    fill_ssh_secrets(&state.store, &mut cfg);
    cfg.id = String::new();
    cfg.name = name;
    let saved = save_cfg(&state, cfg)?;
    connections_changed(&window);
    Ok(saved)
}

#[tauri::command]
fn reorder_connections(window: tauri::WebviewWindow, state: State<'_, Arc<AppState>>, ids: Vec<String>) -> CmdResult<()> {
    {
        let mut conns = state.conns.lock();
        conns.sort_by_key(|c| ids.iter().position(|i| *i == c.id).unwrap_or(usize::MAX));
        state.store.save_connections(&conns).map_err(err)?;
    }
    connections_changed(&window);
    Ok(())
}

#[tauri::command]
fn delete_connection(window: tauri::WebviewWindow, state: State<'_, Arc<AppState>>, id: String) -> CmdResult<()> {
    // As Desconectar: the connections its sessions free on closing are closed too, not left pooled (#242).
    close_sessions(&state, &id);
    // Hasta cerrar Celer, en memoria: «Deshacer» la devuelve con la conexión.
    let accounts = std::iter::once(id.clone()).chain(SshConfig::ACCOUNTS.iter().map(|a| ssh_account(&id, a)));
    for account in accounts {
        if let Some(p) = state.store.get_password(&account) {
            state.trash.lock().insert(account.clone(), p);
        }
        state.store.delete_password(&account);
    }
    entra::forget(&id);
    {
        let mut conns = state.conns.lock();
        conns.retain(|c| c.id != id);
        state.store.save_connections(&conns).map_err(err)?;
    }
    connections_changed(&window);
    Ok(())
}

/// «Probar conexión»: cada paso con su tiempo (resolver el nombre, abrir el puerto, TLS, iniciar sesión, la base; o el
/// túnel SSH y el reenvío) y, si falla, qué hacer. Solo falla del todo si ni siquiera se puede intentar (falta un
/// driver, el túnel SSH está a medio configurar).
#[tauri::command]
async fn test_connection(state: State<'_, Arc<AppState>>, cfg: ConnConfig) -> CmdResult<probe::Report> {
    let app = state.inner().clone();
    let area = driver_area(&cfg);
    let (tx, rx) = tokio::sync::oneshot::channel();
    // En un hilo propio: resolver nombres, abrir sockets y los drivers bloquean (y algunos llevan su propio runtime).
    std::thread::Builder::new()
        .name("celer-test-connection".into())
        .spawn(move || {
            let report = prepare(&app.store, cfg.clone()).map(|p| probe::run(&cfg, p.connector, &p.route, p.ssh.as_deref()));
            let _ = tx.send(report);
        })
        .map_err(err)?;
    let r: CmdResult<probe::Report> = rx.await.map_err(|_| "La prueba de conexión terminó inesperadamente".to_string())?;
    // A failed test goes to the local error log too (what the driver said, scrubbed).
    match &r {
        Ok(report) if !report.ok && !report.error.is_empty() => errlog::record(&area, &report.error, ""),
        Err(e) => errlog::record(&area, e, ""),
        _ => {}
    }
    r
}

/// A host key shown to the user (`SSH_HOST_UNKNOWN:<token>:`): server, type and fingerprint.
#[tauri::command]
fn ssh_host_key(token: String) -> Option<ssh::HostKeyInfo> {
    ssh::pending_info(&token)
}

/// «Confiar en esta clave»: the key goes to Celer's known_hosts and the next connection goes on.
#[tauri::command]
fn ssh_trust_host_key(state: State<'_, Arc<AppState>>, token: String) -> CmdResult<ssh::HostKeyInfo> {
    ssh::trust(&state.store.dir, &token).map_err(err)
}

/// The SSH password typed in the connect prompt: kept in memory for this run, for the next sessions of the connection.
/// An empty one forgets it (it was refused), so the next connect asks again.
#[tauri::command]
fn set_session_ssh_password(state: State<'_, Arc<AppState>>, conn_id: String, password: String) {
    state.store.set_session_secret(&ssh_account(&conn_id, "ssh-password"), &password);
}

/// One connection of an export «con contraseñas»: its id and the secret entries the interface took out of its
/// "Parámetros extra" / ODBC string.
#[derive(serde::Deserialize)]
struct SecretRequest {
    id: String,
    #[serde(default)]
    inline: Option<serde_json::Value>,
}

/// The `secrets` block of an export with passwords (format v2), keyed by the connection's position in the file:
/// sealed with `passphrase` (Argon2id + AES-256-GCM), or in clear without one. The secrets are read here from the
/// credential store and never cross to the interface.
#[tauri::command]
async fn export_secrets(state: State<'_, Arc<AppState>>, items: Vec<SecretRequest>, passphrase: Option<String>) -> CmdResult<serde_json::Value> {
    let app = state.inner().clone();
    // Argon2id takes a moment: off the main thread.
    tokio::task::spawn_blocking(move || {
        let conns = app.conns.lock().clone();
        let requests = items.into_iter().map(|i| (i.id, i.inline)).collect();
        let sets = secrets::collect(&conns, requests, |account| app.store.get_password(account));
        secrets::seal(&sets, passphrase.as_deref()).map_err(err)
    })
    .await
    .map_err(err)?
}

/// The secrets of an imported v2 file, for the connections it creates (saved straight to the credential store). A
/// wrong passphrase fails with `SECRETS_PASSPHRASE:` and returns none.
#[tauri::command]
async fn open_secrets(block: serde_json::Value, passphrase: Option<String>) -> CmdResult<std::collections::BTreeMap<String, secrets::SecretSet>> {
    // Argon2id takes a moment: off the main thread.
    tokio::task::spawn_blocking(move || secrets::open(&block, passphrase.as_deref()).map_err(err)).await.map_err(err)?
}

/// An Informix connection over JDBC is about to open: Java starts now, while the user types the password.
#[tauri::command]
fn jdbc_prewarm(state: State<'_, Arc<AppState>>, conn_id: String) {
    let Ok(cfg) = state.conn(&conn_id) else { return };
    if cfg.kind != DbKind::Informix || !matches!(cfg.informix_mode.as_str(), "jdbc" | "auto") {
        return;
    }
    let app = state.inner().clone();
    std::thread::spawn(move || {
        if informix_mode(&cfg) == "jdbc" {
            if let Ok((rt, _)) = jdbc_runtime(&app.store) {
                jdbc::prewarm(rt);
            }
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionInfo {
    session_id: String,
    database: String,
    server_info: String,
    /// Lo que tardó en estar lista (iniciar sesión, o tomar una conexión libre de la misma configuración).
    connect_ms: u64,
    reused: bool,
    /// The driver and protocol it uses, for «Reportar un fallo» (no host, user or database).
    driver: String,
}

/// Tests of every engine: the part of the server banner a report keeps (before " — ", src/report.ts engineLine) names
/// the product and version, never the server, the user or the database.
#[cfg(test)]
pub(crate) fn assert_report_banner(engine: &str, banner: &str, secrets: &[&str]) {
    let kept = banner.lines().next().unwrap_or("").split(" — ").next().unwrap_or("").trim();
    println!("reporte ({engine}): «{kept}»");
    assert!(kept.chars().any(|c| c.is_ascii_digit()), "{engine}: sin versión en «{kept}»");
    for s in secrets.iter().filter(|s| s.len() >= 3) {
        assert!(!kept.to_lowercase().contains(&s.to_lowercase()), "{engine}: «{s}» está en lo que se reportaría: {kept}");
    }
}

/// The driver a connection uses, in a few words: what a bug report says about it (nothing that names the server).
fn driver_label(cfg: &ConnConfig) -> String {
    match cfg.kind {
        DbKind::Postgres | DbKind::Mysql => "nativo".into(),
        DbKind::Mssql => "TDS nativo".into(),
        DbKind::Sqlite => "embebido".into(),
        DbKind::Mongo => "nativo (mongodb)".into(),
        DbKind::Informix => match informix_mode(cfg) {
            "jdbc" => "JDBC (puente de Celer)".into(),
            "sqli" => "Client SDK (ODBC, SQLI)".into(),
            _ => "IBM CLI (DRDA)".into(),
        },
        DbKind::Odbc => odbc_driver_name(&cfg.odbc_conn_str),
    }
}

/// "ODBC · <driver>" from a connection string's Driver={…}, or "ODBC · DSN" (a DSN's name may say whose it is).
fn odbc_driver_name(conn_str: &str) -> String {
    let driver = conn_str.split(';').find_map(|part| {
        let (k, v) = part.split_once('=')?;
        k.trim().eq_ignore_ascii_case("driver").then(|| v.trim().trim_start_matches('{').trim_end_matches('}').trim().to_string())
    });
    match driver.filter(|d| !d.is_empty()) {
        Some(d) => format!("ODBC · {}", d.chars().take(60).collect::<String>()),
        None => "ODBC · DSN".into(),
    }
}

/// Abre una sesión vigilada (guard.rs): ya en la base y con el modo de transacción que pide la pestaña, sin idas y
/// vueltas después; reconecta sola si la conexión se corta y avisa si con ello se pierde estado.
#[tauri::command]
async fn open_session(
    state: State<'_, Arc<AppState>>,
    conn_id: String,
    password: Option<String>,
    database: Option<String>,
    autocommit: Option<bool>,
) -> CmdResult<SessionInfo> {
    let mut cfg = state.conn(&conn_id)?;
    if password.is_some() {
        cfg.password = password;
    }
    let wanted = database.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
    // Los motores que eligen la base al conectar entran ya en ella (sin USE ni, en PostgreSQL, otra conexión).
    if let Some(db) = &wanted {
        if matches!(cfg.kind, DbKind::Postgres | DbKind::Mysql | DbKind::Mssql | DbKind::Informix) {
            cfg.database = db.clone();
        }
    }
    // SQLite y ODBC no tienen campo de base: un valor que quedó de otro motor no cuenta (la sesión no abriría).
    let home = match cfg.kind {
        DbKind::Sqlite | DbKind::Odbc => wanted.unwrap_or_default(),
        _ => wanted.unwrap_or_else(|| cfg.database.trim().to_string()),
    };
    let prepared = prepare(&state.store, cfg)?;
    let opts = guard::Opts { kind: prepared.kind, owner: conn_id.clone(), key: prepared.key, database: home, autocommit: autocommit.unwrap_or(true) };
    let connector = prepared.connector;
    let timing = Arc::new(Mutex::new((0u64, false)));
    let seen = timing.clone();
    let area = driver_area(&state.conn(&conn_id)?);
    let driver = driver_label(&state.conn(&conn_id)?);
    let h = SessionHandle::open(conn_id, move || {
        let g = guard::Guarded::open(connector, opts)?;
        *seen.lock() = (g.connect_ms, g.reused);
        Ok(Box::new(g) as Box<dyn Driver>)
    })
    .await
    .map_err(|e| {
        errlog::record(&area, &e.to_string(), "");
        err(e)
    })?;
    let (database, server_info) = h
        .run(|d| {
            Ok((
                d.current_database().unwrap_or_default(),
                d.server_info().unwrap_or_default(),
            ))
        })
        .await
        .map_err(err)?;
    let (connect_ms, reused) = *timing.lock();
    let id = uuid::Uuid::new_v4().to_string();
    state.sessions.insert(id.clone(), Arc::new(h));
    Ok(SessionInfo {
        session_id: id,
        database,
        server_info,
        connect_ms,
        reused,
        driver,
    })
}

/// Comprueba una sesión (una ida y vuelta barata si lleva un rato parada, o siempre con `force`) y la reconecta si se
/// cortó: la interfaz lo pide al volver de una suspensión o cuando el usuario lo pide.
#[tauri::command]
async fn check_session(state: State<'_, Arc<AppState>>, session_id: String, force: bool) -> CmdResult<Health> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    h.run(move |d| Ok(d.health(force))).await.map_err(err)
}

#[tauri::command]
fn close_session(state: State<'_, Arc<AppState>>, session_id: String) {
    if let Some(h) = state.sessions.remove(&session_id) {
        h.cancel();
    }
}

/// Disconnect: closes every session of a connection (explorer, consoles, tables, exports, temporary ones) and
/// returns how many there were.
#[tauri::command]
fn close_connection_sessions(state: State<'_, Arc<AppState>>, conn_id: String) -> usize {
    let closed = close_sessions(&state, &conn_id);
    sqlite::forget_memory(&conn_id);
    closed
}

/// Closes every session of a connection (Desconectar, deleting it) and the free connections they leave behind.
fn close_sessions(state: &AppState, conn_id: &str) -> usize {
    let closed = state.sessions.remove_for_conn(conn_id);
    for h in &closed {
        h.cancel();
    }
    // Las sesiones se cierran en sus hilos (y dejan su conexión libre si pueden): las libres se cierran un poco
    // después, cuando ya han llegado.
    let id = conn_id.to_string();
    std::thread::spawn(move || {
        forget_free(&id);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        forget_free(&id);
    });
    closed.len()
}

#[tauri::command]
async fn execute(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    sql: String,
    fetch: usize,
    timeout_secs: Option<u64>,
) -> CmdResult<ExecOutput> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    check_read_only(&state.conn(&h.conn_id)?, &sql)?;
    // Ajustes › Ejecución: the deadline counts from when the statement starts on the session's thread.
    let cancel = h.canceller();
    let secs = timeout_secs.unwrap_or(0);
    let r = h.run(move |d| Ok(session::with_deadline(cancel, secs, || d.execute(&sql, fetch)))).await.map_err(err)?;
    log_driver(&state, &h.conn_id, r)
}

/// A read-only connection refuses user SQL that modifies data. Every command that runs user SQL calls this.
/// Every statement of the batch is checked (a leading SELECT must not hide a later DELETE).
fn check_read_only(cfg: &ConnConfig, sql: &str) -> CmdResult<()> {
    let writes = match cfg.kind {
        DbKind::Mongo => mongo::writes(sql),
        _ => session::is_mutating(sql) || mcp::batch_writes(sql, cfg.kind),
    };
    if cfg.read_only && writes {
        return Err(
            "La conexión es de solo lectura: no se permiten sentencias que modifiquen datos".into(),
        );
    }
    Ok(())
}

#[tauri::command]
async fn fetch(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    n: usize,
) -> CmdResult<FetchOutput> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    log_driver(&state, &h.conn_id, h.run(move |d| d.fetch(n)).await.map_err(err))
}

#[tauri::command]
async fn close_cursor(state: State<'_, Arc<AppState>>, session_id: String) -> CmdResult<()> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    h.run(|d| d.close_cursor()).await.map_err(err)
}

#[tauri::command]
fn cancel(state: State<'_, Arc<AppState>>, session_id: String) -> CmdResult<()> {
    let export = state.exports.lock().get(&session_id).cloned();
    if let Some(flag) = &export {
        flag.store(true, Ordering::Relaxed);
    }
    match state.sessions.get(&session_id) {
        Ok(h) => h.cancel(),
        // An export still connecting has no session yet: the flag stops it once it starts.
        Err(_) if export.is_some() => {}
        Err(e) => return Err(err(e)),
    }
    Ok(())
}

/// Keepalive of a session (#97): checked (and reconnected if it was cut) when it has been idle for `idle_secs`;
/// `None` when it was not idle that long, has a result open, or is busy (the check waits for nothing: a session at
/// work answers when its statement ends).
#[tauri::command]
async fn keep_alive_session(state: State<'_, Arc<AppState>>, session_id: String, idle_secs: u64) -> CmdResult<Option<Health>> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    if h.busy() {
        return Ok(None);
    }
    h.run(move |d| Ok(d.keep_alive(std::time::Duration::from_secs(idle_secs)))).await.map_err(err)
}

/// What a session is doing besides the statement itself (reading the rest of a result to keep the session), while
/// it runs.
#[tauri::command]
fn session_progress(state: State<'_, Arc<AppState>>, session_id: String) -> Option<String> {
    state.sessions.get(&session_id).ok().and_then(|h| h.progress())
}

#[tauri::command]
async fn set_autocommit(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    on: bool,
) -> CmdResult<bool> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    log_driver(&state, &h.conn_id, h.run(move |d| d.set_autocommit(on)).await.map_err(err))
}

#[tauri::command]
async fn commit(state: State<'_, Arc<AppState>>, session_id: String) -> CmdResult<bool> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    log_driver(&state, &h.conn_id, h.run(|d| d.commit()).await.map_err(err))
}

#[tauri::command]
async fn rollback(state: State<'_, Arc<AppState>>, session_id: String) -> CmdResult<bool> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    log_driver(&state, &h.conn_id, h.run(|d| d.rollback()).await.map_err(err))
}

#[tauri::command]
async fn meta_children(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    path: Vec<String>,
) -> CmdResult<Vec<MetaNode>> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    log_driver(&state, &h.conn_id, h.run(move |d| d.children(&path)).await.map_err(err))
}

/// Every foreign key of a schema (its explorer path) in one go, for the E-R diagram.
#[tauri::command]
async fn schema_foreign_keys(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    path: Vec<String>,
) -> CmdResult<Vec<SchemaForeignKey>> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    h.run(move |d| d.schema_foreign_keys(&path)).await.map_err(err)
}

#[tauri::command]
async fn table_columns(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    obj: ObjectRef,
) -> CmdResult<Vec<TableColumn>> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    log_driver(&state, &h.conn_id, h.run(move |d| d.table_columns(&obj)).await.map_err(err))
}

#[tauri::command]
async fn object_ddl(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    obj: ObjectRef,
) -> CmdResult<String> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    log_driver(&state, &h.conn_id, h.run(move |d| d.ddl(&obj)).await.map_err(err))
}

#[tauri::command]
async fn completion(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    database: String,
) -> CmdResult<CompletionSchema> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    h.run(move |d| d.completion(&database)).await.map_err(err)
}

#[tauri::command]
async fn list_databases(
    state: State<'_, Arc<AppState>>,
    session_id: String,
) -> CmdResult<Vec<String>> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    log_driver(&state, &h.conn_id, h.run(|d| d.databases()).await.map_err(err))
}

#[tauri::command]
async fn use_database(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    database: String,
) -> CmdResult<String> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    h.run(move |d| {
        d.use_database(&database)?;
        d.current_database()
    })
    .await
    .map_err(err)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ObjectSql {
    qualified: String,
    select: String,
}

#[tauri::command]
async fn object_sql(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    obj: ObjectRef,
) -> CmdResult<ObjectSql> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    h.run(move |d| {
        let q = d.qualified_name(&obj);
        Ok(ObjectSql {
            select: format!("SELECT * FROM {q}"),
            qualified: q,
        })
    })
    .await
    .map_err(err)
}

#[tauri::command]
async fn quote_idents(
    state: State<'_, Arc<AppState>>,
    session_id: String,
    names: Vec<String>,
) -> CmdResult<Vec<String>> {
    let h = state.sessions.get(&session_id).map_err(err)?;
    h.run(move |d| Ok(names.iter().map(|n| d.quote_ident(n)).collect()))
        .await
        .map_err(err)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportProgress {
    export_id: String,
    rows: u64,
}

#[tauri::command]
async fn export_query(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    conn_id: String,
    database: String,
    sql: String,
    export_id: String,
    options: export::ExportOptions,
) -> CmdResult<u64> {
    let cfg = state.conn(&conn_id)?;
    check_read_only(&cfg, &sql)?;
    let engine = cfg.kind;
    let connector = state.make_connector(cfg)?;
    // Se registra para poder cancelarla con `cancel(export_id)`, también mientras conecta.
    let stop = Arc::new(AtomicBool::new(false));
    state.exports.lock().insert(export_id.clone(), stop.clone());
    let res = run_export(&app, &state, conn_id, database, sql, &export_id, options, engine, connector, stop).await;
    state.sessions.remove(&export_id);
    state.exports.lock().remove(&export_id);
    res.map_err(err)
}

/// «Exportar selección…»: rows the grid holds (a multiple selection, in screen order) written as a file, with the
/// same formats and options as `export_query`. `engine` writes the SQL literals; `quoted` are the column names.
#[tauri::command]
async fn export_grid_rows(
    columns: Vec<ColumnInfo>,
    rows: Vec<Vec<Cell>>,
    quoted: Vec<String>,
    engine: DbKind,
    options: export::ExportOptions,
) -> CmdResult<u64> {
    tokio::task::spawn_blocking(move || export::export_grid(columns, &rows, &quoted, &options, engine).map_err(err))
        .await
        .map_err(err)?
}

#[allow(clippy::too_many_arguments)]
async fn run_export(
    app: &tauri::AppHandle,
    state: &AppState,
    conn_id: String,
    database: String,
    sql: String,
    export_id: &str,
    options: export::ExportOptions,
    engine: DbKind,
    connector: impl FnOnce() -> anyhow::Result<Box<dyn Driver>> + Send + 'static,
    stop: Arc<AtomicBool>,
) -> anyhow::Result<u64> {
    let h = Arc::new(SessionHandle::open(conn_id, connector).await?);
    if stop.load(Ordering::Relaxed) {
        anyhow::bail!(export::CANCELLED);
    }
    state.sessions.insert(export_id.to_string(), h.clone());
    let eid = export_id.to_string();
    let app = app.clone();
    h.run(move |d| {
        if !database.is_empty() {
            let _ = d.use_database(&database);
        }
        let last = std::cell::Cell::new(std::time::Instant::now());
        let progress = |rows| {
            if last.get().elapsed().as_millis() > 250 {
                last.set(std::time::Instant::now());
                let _ = app.emit(
                    "export-progress",
                    ExportProgress {
                        export_id: eid.clone(),
                        rows,
                    },
                );
            }
        };
        let res = export::export(d, &sql, &options, engine, &progress, &|| stop.load(Ordering::Relaxed));
        // A cancel that interrupted the statement itself reads as the driver's error: say it was cancelled.
        match res {
            Err(_) if stop.load(Ordering::Relaxed) => anyhow::bail!(export::CANCELLED),
            r => r,
        }
    })
    .await
}

/// «Historial de la fila» (rowhistory.rs): the row's past values from Informix's logical logs, on a connection of its
/// own. `history_id` registers it for `cancel`, which stops the read between two reads of the CDC session. Engines
/// and protocols without it answer «unavailable» with the reason, never an error.
#[tauri::command]
async fn row_history(
    state: State<'_, Arc<AppState>>,
    conn_id: String,
    password: Option<String>,
    history_id: String,
    request: rowhistory::Request,
) -> CmdResult<rowhistory::History> {
    let mut cfg = state.conn(&conn_id)?;
    let mode = if cfg.kind == DbKind::Informix { informix_mode(&cfg) } else { "" };
    if let Some(reason) = rowhistory::unavailable(cfg.kind, mode) {
        return Ok(rowhistory::History::unavailable(reason));
    }
    if password.as_deref().is_some_and(|p| !p.is_empty()) {
        cfg.password = password;
    } else if !cfg.integrated_auth {
        cfg.password = state.store.get_password(&cfg.id).or(cfg.password);
    }
    // Through the connection's SSH tunnel, as its sessions connect (the protocol is resolved: it decides the port).
    cfg.informix_mode = mode.to_string();
    fill_ssh_secrets(&state.store, &mut cfg);
    let tunnel = if cfg.ssh.active(cfg.kind) { Some(ssh::Plan::new(&cfg, &state.store.dir).map_err(err)?) } else { None };
    let (rt, _) = jdbc_runtime(&state.store)?;
    let dir = state.store.dir.clone();
    let stop = Arc::new(AtomicBool::new(false));
    state.exports.lock().insert(history_id.clone(), stop.clone());
    let (tx, rx) = tokio::sync::oneshot::channel();
    let spawned = std::thread::Builder::new().name("celer-row-history".into()).spawn(move || {
        let _ = tx.send(rowhistory::read_via(cfg, tunnel.as_ref(), rt, request, &stop, Some(&dir)));
    });
    let res = match spawned {
        Ok(_) => rx.await.map_err(|_| "La lectura del historial terminó inesperadamente".to_string()).and_then(|r| r.map_err(err)),
        Err(e) => Err(err(e)),
    };
    state.exports.lock().remove(&history_id);
    res
}

// Off the main thread: both read history.jsonl, and adding may compact it.
#[tauri::command(async)]
fn add_history(state: State<'_, Arc<AppState>>, entry: HistoryEntry) -> CmdResult<()> {
    state.store.add_history(&entry).map_err(err)
}

#[tauri::command(async)]
fn get_history(state: State<'_, Arc<AppState>>, filter: String, limit: usize) -> Vec<HistoryEntry> {
    state.store.history(&filter, limit)
}

#[tauri::command]
fn clear_history(state: State<'_, Arc<AppState>>) -> CmdResult<()> {
    state.store.clear_history().map_err(err)
}

/// Ajustes › Historial: how many queries and how many days are kept. Returns how many entries were dropped.
#[tauri::command(async)]
fn set_history_retention(state: State<'_, Arc<AppState>>, max: usize, days: u64) -> CmdResult<usize> {
    state.store.set_history_retention(max, days).map_err(err)
}

// Off the main thread: a locked file is retried for a moment.
#[tauri::command(async)]
fn load_json(state: State<'_, Arc<AppState>>, name: String) -> CmdResult<serde_json::Value> {
    if !matches!(name.as_str(), "settings" | "workspace" | "library" | "variables" | "reports") {
        return Err("Nombre no permitido".into());
    }
    state.store.load_json(&format!("{name}.json")).map_err(err)
}

/// Ajustes, biblioteca y variables, que comparten todas las ventanas. `merge`: `value` trae solo unas claves, que se
/// ponen sobre lo que tiene el fichero (dos ventanas que cambian ajustes distintos a la vez no se deshacen nada).
/// La disposición de las ventanas (`workspace.json`) la escribe windows.rs con la parte de cada una.
#[tauri::command]
fn save_json(
    window: tauri::WebviewWindow,
    state: State<'_, Arc<AppState>>,
    name: String,
    value: serde_json::Value,
    merge: Option<bool>,
) -> CmdResult<()> {
    if !matches!(name.as_str(), "settings" | "library" | "variables" | "reports") {
        return Err("Nombre no permitido".into());
    }
    let file = format!("{name}.json");
    let _writing = state.files.lock();
    let value = if merge.unwrap_or(false) {
        merged(state.store.read(&file).as_deref(), value)
    } else {
        value
    };
    state
        .store
        .write_atomic(&file, &serde_json::to_string(&value).map_err(err)?)
        .map_err(err)?;
    // Las demás ventanas se ponen al día (windows.ts, "celer://shared").
    let _ = window.emit("celer://shared", serde_json::json!({ "name": name, "value": value, "from": window.label() }));
    Ok(())
}

/// Las claves de primer nivel de `patch` sobre el objeto de `current` (lo que no sea un objeto se descarta).
fn merged(current: Option<&str>, patch: serde_json::Value) -> serde_json::Value {
    let mut base = current
        .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
        .filter(|value| value.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    if let (Some(target), serde_json::Value::Object(changes)) = (base.as_object_mut(), patch) {
        for (key, value) in changes {
            target.insert(key, value);
        }
    }
    base
}

// Off the main thread (as the other file commands): a large file would freeze every window while it is read.
#[tauri::command(async)]
fn read_text_file(path: String) -> CmdResult<TextFile> {
    let bytes = std::fs::read(&path).map_err(err)?;
    let encoding = detect_encoding(&bytes).to_string();
    Ok(TextFile { text: decode_text(&bytes), encoding })
}

#[derive(Serialize)]
struct TextFile {
    text: String,
    /// utf-8 | utf-8-bom | utf-16le | utf-16be | windows-1252: saving writes it back the same way.
    encoding: String,
}

/// La codificación que `decode_text` usa para estos bytes.
fn detect_encoding(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return "utf-8-bom";
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return "utf-16le";
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return "utf-16be";
    }
    if bytes.len() >= 4 {
        let sample = &bytes[..bytes.len().min(4096) & !1];
        let zeros = |offset: usize| sample.iter().skip(offset).step_by(2).filter(|&&b| b == 0).count();
        let half = sample.len() / 2;
        if zeros(1) * 10 > half * 6 && zeros(0) * 10 < half {
            return "utf-16le";
        }
        if zeros(0) * 10 > half * 6 && zeros(1) * 10 < half {
            return "utf-16be";
        }
    }
    if std::str::from_utf8(bytes).is_ok() {
        "utf-8"
    } else {
        "windows-1252"
    }
}

/// Texto en la codificación pedida. Windows-1252 solo si todos los caracteres caben; si no, UTF-8 (devuelve la
/// codificación usada).
fn encode_text(text: &str, encoding: &str) -> (Vec<u8>, &'static str) {
    match encoding {
        "utf-8-bom" => ([&[0xEF, 0xBB, 0xBF][..], text.as_bytes()].concat(), "utf-8-bom"),
        "utf-16le" => ([0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(|u| u.to_le_bytes())).collect(), "utf-16le"),
        "utf-16be" => ([0xFE, 0xFF].into_iter().chain(text.encode_utf16().flat_map(|u| u.to_be_bytes())).collect(), "utf-16be"),
        "windows-1252" => {
            let bytes: Option<Vec<u8>> = text
                .chars()
                .map(|c| (0u8..=255).find(|&b| windows_1252(b) == c))
                .collect();
            match bytes {
                Some(b) => (b, "windows-1252"),
                None => (text.as_bytes().to_vec(), "utf-8"),
            }
        }
        _ => (text.as_bytes().to_vec(), "utf-8"),
    }
}

/// Texto de un fichero .sql con la codificación detectada: BOM de UTF-8 o UTF-16 (LE/BE), UTF-16 sin BOM
/// (muchos ceros alternos, como los que guarda SSMS), UTF-8 válido y, si no, Windows-1252 (ANSI de Windows).
fn decode_text(bytes: &[u8]) -> String {
    let utf16 = |data: &[u8], le: bool| {
        let units = data
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .collect::<Vec<_>>();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        return utf16(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        return utf16(rest, false);
    }
    if bytes.len() >= 4 {
        let sample = &bytes[..bytes.len().min(4096) & !1];
        let zeros = |offset: usize| sample.iter().skip(offset).step_by(2).filter(|&&b| b == 0).count();
        let half = sample.len() / 2;
        if zeros(1) * 10 > half * 6 && zeros(0) * 10 < half {
            return utf16(bytes, true);
        }
        if zeros(0) * 10 > half * 6 && zeros(1) * 10 < half {
            return utf16(bytes, false);
        }
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| windows_1252(b)).collect(),
    }
}

/// Un byte de Windows-1252: igual que Latin-1 salvo 0x80–0x9F (€, comillas tipográficas, guiones…).
fn windows_1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    if (0x80..0xA0).contains(&b) {
        HIGH[(b - 0x80) as usize]
    } else {
        b as char
    }
}

#[cfg(test)]
mod data_dir_tests {
    use super::data_dir_from;
    use std::path::PathBuf;

    fn args(a: &[&str]) -> impl Iterator<Item = String> {
        a.iter().map(|s| s.to_string()).collect::<Vec<_>>().into_iter()
    }

    #[test]
    fn the_command_line_wins_over_the_environment() {
        let env = Some("D:\\env".into());
        assert_eq!(data_dir_from(args(&["--data-dir", "D:\\a b"]), env.clone()), Some(PathBuf::from("D:\\a b")));
        assert_eq!(data_dir_from(args(&["--data-dir=E:\\celer"]), env.clone()), Some(PathBuf::from("E:\\celer")));
        assert_eq!(data_dir_from(args(&["--mcp"]), env.clone()), Some(PathBuf::from("D:\\env")));
        // An empty value is no override; nor is a flag that only starts like it.
        assert_eq!(data_dir_from(args(&["--data-dir="]), None), None);
        assert_eq!(data_dir_from(args(&["--data-dir"]), None), None);
        assert_eq!(data_dir_from(args(&["--data-directory", "x"]), None), None);
        assert_eq!(data_dir_from(args(&[]), Some("".into())), None);
    }
}

#[cfg(test)]
mod read_only_tests {
    use super::check_read_only;
    use crate::model::{ConnConfig, DbKind};

    #[test]
    fn read_only_refuses_writes() {
        let mut cfg = ConnConfig {
            kind: DbKind::Postgres,
            ..ConnConfig::default()
        };
        assert!(check_read_only(&cfg, "DELETE FROM t RETURNING *").is_ok());
        cfg.read_only = true;
        assert!(check_read_only(&cfg, "DELETE FROM t RETURNING *").is_err());
        assert!(check_read_only(&cfg, "SELECT 1; DELETE FROM t").is_err());
        assert!(check_read_only(&cfg, "SELECT * FROM t").is_ok());
        // Writes the first keyword does not show, and ways to turn the server's read-only mode off.
        assert!(check_read_only(&cfg, "DO $$ BEGIN DELETE FROM t; END $$").is_err());
        assert!(check_read_only(&cfg, "EXPLAIN ANALYZE DELETE FROM t").is_err());
        assert!(check_read_only(&cfg, "explain (analyze, buffers) update t set a = 1").is_err());
        assert!(check_read_only(&cfg, "SET default_transaction_read_only = off").is_err());
        assert!(check_read_only(&cfg, "SELECT set_config('default_transaction_read_only', 'off', false)").is_err());
        assert!(check_read_only(&cfg, "BEGIN READ WRITE").is_err());
        assert!(check_read_only(&cfg, "EXPLAIN DELETE FROM t").is_ok());
        assert!(check_read_only(&cfg, "EXPLAIN ANALYZE SELECT * FROM t").is_ok());
        assert!(check_read_only(&cfg, "SHOW default_transaction_read_only").is_ok());
        cfg.kind = DbKind::Mysql;
        assert!(check_read_only(&cfg, "ANALYZE DELETE FROM t").is_err());
        assert!(check_read_only(&cfg, "SET SESSION TRANSACTION READ WRITE").is_err());
        assert!(check_read_only(&cfg, "ANALYZE TABLE t").is_ok());
        cfg.kind = DbKind::Mssql;
        assert!(check_read_only(&cfg, "sp_executesql N'DELETE FROM t'").is_err());
        assert!(check_read_only(&cfg, "SELECT TOP 10 * FROM t").is_ok());
    }
}

#[cfg(test)]
mod startup_tests {
    use super::{apply_history_retention, Store};

    #[test]
    fn a_damaged_settings_file_is_left_for_the_interface_to_report() {
        let dir = std::env::temp_dir().join(format!("celer-startup-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::new(dir.clone());
        std::fs::write(dir.join("settings.json"), "{\"theme\": \"dark\",").unwrap();
        apply_history_retention(&store);
        assert!(dir.join("settings.json").exists(), "start-up does not set it aside");
        // The interface's load then sets it aside and says where it was kept.
        let err = store.load_json("settings.json").unwrap_err().to_string();
        assert!(err.contains("settings.json.unreadable-"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod text_tests {
    use super::{decode_base64, decode_text, driver_label, ConnConfig, DbKind};

    #[test]
    fn decodes_base64_images() {
        assert_eq!(decode_base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(decode_base64("aGVsbG8").unwrap(), b"hello");
        assert_eq!(decode_base64("AAEC/w==").unwrap(), vec![0, 1, 2, 255]);
        assert!(decode_base64("a$==").is_none());
        assert!(decode_base64("a").is_none());
    }

    #[test]
    fn report_driver_labels_name_no_server() {
        let cfg = |kind: DbKind, mode: &str, odbc: &str| ConnConfig { kind, informix_mode: mode.into(), odbc_conn_str: odbc.into(), host: "db.example".into(), ..Default::default() };
        assert_eq!(driver_label(&cfg(DbKind::Postgres, "", "")), "nativo");
        assert_eq!(driver_label(&cfg(DbKind::Mysql, "", "")), "nativo");
        assert_eq!(driver_label(&cfg(DbKind::Mssql, "", "")), "TDS nativo");
        assert_eq!(driver_label(&cfg(DbKind::Sqlite, "", "")), "embebido");
        assert_eq!(driver_label(&cfg(DbKind::Informix, "drda", "")), "IBM CLI (DRDA)");
        assert_eq!(driver_label(&cfg(DbKind::Informix, "jdbc", "")), "JDBC (puente de Celer)");
        assert_eq!(driver_label(&cfg(DbKind::Informix, "sqli", "")), "Client SDK (ODBC, SQLI)");
        assert_eq!(driver_label(&cfg(DbKind::Odbc, "", "Driver={PostgreSQL Unicode};Server=db.example;Uid=ana;Pwd=x;")), "ODBC · PostgreSQL Unicode");
        assert_eq!(driver_label(&cfg(DbKind::Odbc, "", "DSN=Ventas-Ana;Uid=ana")), "ODBC · DSN");
    }

    #[test]
    fn decodes_common_encodings() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFSELECT 'a\xC3\xB1o'"), "SELECT 'año'");
        assert_eq!(decode_text("SELECT 'año'".as_bytes()), "SELECT 'año'");
        let le: Vec<u8> = [0xFF, 0xFE].into_iter().chain("SELECT 'ñ'".encode_utf16().flat_map(|u| u.to_le_bytes())).collect();
        assert_eq!(decode_text(&le), "SELECT 'ñ'");
        let be: Vec<u8> = [0xFE, 0xFF].into_iter().chain("SELECT 1".encode_utf16().flat_map(|u| u.to_be_bytes())).collect();
        assert_eq!(decode_text(&be), "SELECT 1");
        let no_bom: Vec<u8> = "SELECT 'año' FROM t".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        assert_eq!(decode_text(&no_bom), "SELECT 'año' FROM t");
        assert_eq!(decode_text(b"SELECT 'a\xF1o \x80'"), "SELECT 'año €'");
    }

    #[test]
    fn round_trips_every_encoding() {
        use super::{detect_encoding, encode_text};
        let text = "SELECT 'año €' -- ñ";
        for encoding in ["utf-8", "utf-8-bom", "utf-16le", "utf-16be", "windows-1252"] {
            let (bytes, used) = encode_text(text, encoding);
            assert_eq!(used, encoding);
            assert_eq!(detect_encoding(&bytes), encoding, "{encoding}");
            assert_eq!(decode_text(&bytes), text, "{encoding}");
        }
        // Not representable in Windows-1252: saved as UTF-8 instead.
        assert_eq!(encode_text("中文", "windows-1252").1, "utf-8");
    }
}

// Off the main thread: a test-data script or export can be tens of MB, encoded and written to a slow disk.
// `append` adds the text to the end of a file already started (without the BOM its first part carried), so a file
// too big for one string is written a piece at a time.
#[tauri::command(async)]
fn write_text_file(path: String, content: String, encoding: Option<String>, append: Option<bool>) -> CmdResult<String> {
    write_text(&path, &content, encoding.as_deref().unwrap_or("utf-8"), append.unwrap_or(false)).map_err(err)
}

fn write_text(path: &str, content: &str, encoding: &str, append: bool) -> std::io::Result<String> {
    use std::io::Write;
    let (mut bytes, used) = encode_text(content, encoding);
    if !append {
        std::fs::write(path, bytes)?;
        return Ok(used.to_string());
    }
    let bom = match used {
        "utf-8-bom" => 3,
        "utf-16le" | "utf-16be" => 2,
        _ => 0,
    };
    bytes.drain(..bom);
    std::fs::OpenOptions::new().append(true).open(path)?.write_all(&bytes)?;
    Ok(used.to_string())
}

/// Suffix of a file written in pieces before it takes its real name: the only files `finish_text_file` touches.
const PART_SUFFIX: &str = ".celer-part";

/// Ends a file written in pieces: renames `part` to `path` (replacing it), or deletes `part` when `path` is None
/// (a run cancelled or failed half way leaves nothing behind and the file it would have replaced untouched).
#[tauri::command(async)]
fn finish_text_file(part: String, path: Option<String>) -> CmdResult<()> {
    finish_text(&part, path.as_deref()).map_err(err)
}

fn finish_text(part: &str, path: Option<&str>) -> std::io::Result<()> {
    if !part.ends_with(PART_SUFFIX) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, format!("{part} no es un fichero a medio escribir")));
    }
    match path {
        Some(path) => {
            // Windows' rename does not replace an existing file.
            if std::path::Path::new(path).exists() {
                std::fs::remove_file(path)?;
            }
            std::fs::rename(part, path)
        }
        None => match std::fs::remove_file(part) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

#[cfg(test)]
mod write_text_tests {
    use super::{finish_text, write_text};

    #[test]
    fn writes_a_file_in_pieces() {
        let dir = std::env::temp_dir().join(format!("celer-write-text-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.csv");
        let part = dir.join("out.csv.celer-part");
        let (path, part) = (path.to_str().unwrap(), part.to_str().unwrap());
        std::fs::write(path, "old").unwrap();
        write_text(part, "a;ñ\n", "utf-8-bom", false).unwrap();
        write_text(part, "1;2\n", "utf-8-bom", true).unwrap();
        write_text(part, "3;4\n", "utf-8", true).unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "old", "the old file stays until the end");
        finish_text(part, Some(path)).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), [&[0xEF, 0xBB, 0xBF][..], "a;ñ\n1;2\n3;4\n".as_bytes()].concat(), "one BOM, then every piece");
        assert!(!std::path::Path::new(part).exists());
        // Cancelled: the part goes, the file it would have replaced stays.
        write_text(part, "x", "utf-8", false).unwrap();
        finish_text(part, None).unwrap();
        assert!(!std::path::Path::new(part).exists());
        assert!(std::path::Path::new(path).exists());
        finish_text(part, None).unwrap();
        // Only part files: never another path.
        assert!(finish_text(path, None).is_err());
        assert!(std::path::Path::new(path).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SheetProgress {
    open_id: String,
    rows: u32,
    total: u32,
}

/// Abre una hoja de un libro Excel u OpenDocument para importarla: la deja en memoria y devuelve sus primeras filas
/// con su tipo. Mientras lee un .xlsx avisa del progreso («sheet-progress») y `sheet_cancel(open_id)` la detiene.
#[tauri::command]
async fn sheet_open(app: tauri::AppHandle, path: String, sheet: Option<String>, open_id: String) -> CmdResult<sheets::SheetInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        let last = std::cell::Cell::new(std::time::Instant::now());
        let progress = |rows, total| {
            if rows == total || last.get().elapsed().as_millis() > 150 {
                last.set(std::time::Instant::now());
                let _ = app.emit("sheet-progress", SheetProgress { open_id: open_id.clone(), rows, total });
            }
        };
        sheets::open(&path, sheet.as_deref(), &open_id, &progress)
    })
    .await
    .map_err(err)?
    .map_err(err)
}

#[tauri::command]
fn sheet_cancel(open_id: String) {
    sheets::cancel(&open_id);
}

/// Filas de una hoja abierta (posiciones de la hoja, 0 = fila 1 / columna A), con su tipo.
#[tauri::command(async)]
fn sheet_rows(handle: u64, row0: u32, row1: u32, col0: u32, col1: u32) -> CmdResult<Vec<Vec<sheets::SheetCell>>> {
    sheets::rows(handle, row0, row1, col0, col1).map_err(err)
}

#[tauri::command]
fn sheet_close(handle: u64) {
    sheets::close(handle);
}

#[tauri::command]
fn odbc_drivers() -> CmdResult<Vec<String>> {
    odbc::list_drivers().map_err(err)
}

#[tauri::command]
fn odbc_dsns() -> CmdResult<Vec<String>> {
    odbc::list_dsns().map_err(err)
}

#[tauri::command]
fn ibm_driver_status(state: State<'_, Arc<AppState>>) -> Option<String> {
    drivers::find_cli(state.ibm_driver_setting().as_deref(), &state.store.dir)
        .map(|p| p.to_string_lossy().to_string())
}

#[derive(Clone, Serialize)]
struct DownloadProgress {
    done: u64,
    total: u64,
    /// What is being downloaded, for the drivers (several files in a row).
    what: String,
}

#[tauri::command]
async fn ibm_driver_download(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> CmdResult<String> {
    let dir = state.store.dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let last = std::cell::Cell::new(0u64);
        drivers::download(&dir, |done, total| {
            if done - last.get() > 512 * 1024 || done == total {
                last.set(done);
                let _ = app.emit("driver-download", DownloadProgress { done, total, what: "IBM Data Server Driver".into() });
            }
        })
        .map(|p| p.to_string_lossy().to_string())
    })
    .await
    .map_err(err)?
    .map_err(err)
}

/// Informix drivers on this machine, for Settings › Drivers: IBM CLI, Java and the JDBC driver (every one found, and
/// the one connections use), and the Client SDK's ODBC driver.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InformixDrivers {
    cli: Option<String>,
    java: Vec<drivers::JavaFound>,
    java_used: Option<drivers::JavaFound>,
    java_min: u32,
    jdbc: Vec<drivers::JdbcFound>,
    jdbc_used: Option<drivers::JdbcFound>,
    jdbc_version: &'static str,
    odbc: Vec<String>,
    /// The Client SDK's driver is registered under the name Celer uses: "Automático" takes it.
    sdk_ready: bool,
    /// The JDBC bridge is part of this build.
    bridge: bool,
    /// Celer can download a JRE for this system.
    jre_download: bool,
}

#[tauri::command(async)]
fn informix_drivers(state: State<'_, Arc<AppState>>) -> InformixDrivers {
    let store = &state.store;
    let java = drivers::find_java(setting(store, "javaPath").as_deref(), &store.dir, true);
    let jdbc = drivers::find_jdbc(&drivers::INFORMIX_JDBC, setting(store, "informixJdbcPath").as_deref(), &store.dir);
    let odbc = odbc::informix_odbc_drivers();
    InformixDrivers {
        cli: drivers::find_cli(ibm_driver_setting(store).as_deref(), &store.dir).map(|p| p.to_string_lossy().to_string()),
        java_used: drivers::pick_java(&java).cloned(),
        java,
        java_min: drivers::JAVA_MIN,
        jdbc_used: jdbc.first().cloned(),
        jdbc,
        jdbc_version: drivers::INFORMIX_JDBC.jar.version,
        sdk_ready: odbc.iter().any(|d| d.eq_ignore_ascii_case(odbc::IFX_ODBC_DRIVER)),
        odbc,
        bridge: jdbc::bridge_included(),
        jre_download: drivers::adoptium_platform().is_some(),
    }
}

/// Downloads what Informix over JDBC needs, only when the user asks for it: "java" (Temurin JRE 21, which the
/// interface offers only when no Java was found) or "jdbc" (the driver, from Maven Central). Nothing is run here.
#[tauri::command]
async fn jdbc_download(app: tauri::AppHandle, state: State<'_, Arc<AppState>>, what: String) -> CmdResult<String> {
    let dir = state.store.dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let last = std::cell::Cell::new(0u64);
        let progress = |label: &str, done: u64, total: u64| {
            if done < last.get() || done - last.get() > 256 * 1024 || done == total {
                last.set(done);
                let _ = app.emit("driver-download", DownloadProgress { done, total, what: label.to_string() });
            }
        };
        match what.as_str() {
            "java" => drivers::download_jre(&dir, progress).map(|p| p.to_string_lossy().to_string()),
            "jdbc" => drivers::download_jdbc(&drivers::INFORMIX_JDBC, &dir, progress).map(|f| f.jars.join("\n")),
            _ => Err(anyhow::anyhow!("Descarga desconocida: {what}")),
        }
    })
    .await
    .map_err(err)?
    .map_err(err)
}

#[tauri::command]
fn driver_download_cancel() {
    drivers::cancel_download();
}

/// Starts the bridge with the Java and driver connections would use and loads the driver: what it answers.
#[tauri::command]
async fn jdbc_check(state: State<'_, Arc<AppState>>) -> CmdResult<String> {
    let app = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (rt, label) = jdbc_runtime(&app.store)?;
        let version = jdbc::check(&rt).map_err(err)?;
        Ok(format!("{label} · driver {version} cargado"))
    })
    .await
    .map_err(err)?
}

/// Ajustes › Avisos: a desktop notification (a long query ended while Celer was in the background), and the taskbar
/// button asks for attention in case notifications are off for Celer.
#[tauri::command]
fn desktop_notify(window: tauri::WebviewWindow, title: String, body: String) {
    use tauri_plugin_notification::NotificationExt;
    let _ = window.app_handle().notification().builder().title(title).body(body).show();
    let _ = window.request_user_attention(Some(tauri::UserAttentionType::Informational));
}

// ───────────── Reportar / Sugerir ─────────────

/// The images of a report (PNG, base64) as files in `<data>/reports/<id>/`, to attach them on GitHub by hand. Returns
/// the paths written; the folder holds only this report's images.
#[tauri::command(async)]
fn report_save_images(state: State<'_, Arc<AppState>>, id: String, images: Vec<(String, String)>) -> CmdResult<Vec<String>> {
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("Identificador de reporte no válido".into());
    }
    let dir = state.store.dir.join("reports").join(&id);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let mut paths = Vec::new();
    for (i, (name, data)) in images.iter().enumerate() {
        let stem: String = name.chars().filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_')).take(40).collect();
        let file = dir.join(format!("{:02}-{}.png", i + 1, if stem.is_empty() { "imagen".into() } else { stem }));
        let b64 = data.split_once(',').map(|(_, b)| b).unwrap_or(data);
        std::fs::write(&file, decode_base64(b64).ok_or("Imagen no válida")?).map_err(err)?;
        paths.push(file.to_string_lossy().into_owned());
    }
    Ok(paths)
}

/// Whether a GitHub token for sending reports is saved (the token itself never goes back to the interface).
#[tauri::command]
fn report_token_status() -> bool {
    report::token_get().is_some()
}

/// Keeps the GitHub token in the system's credential store; an empty one removes it.
#[tauri::command]
fn report_token_set(token: String) -> CmdResult<()> {
    report::token_set(&token)
}

/// Creates the report's issue on GitHub with the saved token: its number and address.
#[tauri::command(async)]
fn report_create_issue(title: String, body: String, labels: Vec<String>) -> CmdResult<report::CreatedIssue> {
    report::create_issue(&title, &body, &labels)
}

/// Standard base64 (with or without padding); None if it is not.
fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace() && *b != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut n = 0u32;
        for (i, &c) in chunk.iter().enumerate() {
            n |= value(c)? << (18 - 6 * i);
        }
        let len = match chunk.len() {
            4 => 3,
            3 => 2,
            2 => 1,
            _ => return None,
        };
        out.extend_from_slice(&n.to_be_bytes()[1..1 + len]);
    }
    Some(out)
}

// ───────────── Registro de errores (errlog.rs) ─────────────

/// An unhandled error of the interface, or a call to the core that failed, for the local error log.
#[tauri::command]
fn error_log_add(area: String, message: String, stack: Option<String>) {
    errlog::record(&area, &message, stack.as_deref().unwrap_or(""));
}

/// Ayuda › Registro de errores: the newest entries first.
#[tauri::command(async)]
fn error_log_list(limit: usize) -> Vec<errlog::Entry> {
    errlog::entries(limit)
}

#[tauri::command(async)]
fn error_log_clear() -> CmdResult<()> {
    errlog::clear().map_err(err)
}

/// The log file (for «Abrir carpeta», which shows it selected in its folder).
#[tauri::command]
fn error_log_path() -> CmdResult<String> {
    let dir = errlog::folder().ok_or("El registro de errores no está disponible")?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    let file = dir.join("errors.log");
    if !file.exists() {
        std::fs::write(&file, "").map_err(err)?;
    }
    Ok(file.to_string_lossy().into_owned())
}

#[tauri::command]
fn app_info(state: State<'_, Arc<AppState>>) -> serde_json::Value {
    serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "dataDir": state.store.dir.to_string_lossy(),
        "os": format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    })
}

// ───────────── Migración desde otras herramientas ─────────────

/// Connection files of DBeaver and DbVisualizer found on this machine (read-only).
#[tauri::command]
async fn migration_sources() -> Vec<migrate::SourceFile> {
    tauri::async_runtime::spawn_blocking(migrate::find_sources).await.unwrap_or_default()
}

/// DBeaver's encrypted credentials next to a listed data-sources.json: only when the user ticked «Importar también las
/// contraseñas guardadas» and pressed Importar.
#[tauri::command]
async fn migration_dbeaver_credentials(path: String) -> CmdResult<Option<String>> {
    tauri::async_runtime::spawn_blocking(move || migrate::dbeaver_credentials(&path)).await.map_err(err)?
}

// ───────────── Actualizaciones ─────────────

#[tauri::command]
async fn update_check() -> CmdResult<update::UpdateInfo> {
    tauri::async_runtime::spawn_blocking(update::check).await.map_err(err)?.map_err(err)
}

/// Where updates are downloaded: `updates` in Celer's local data folder (%LOCALAPPDATA%\es.celer.app on Windows: not
/// the roaming profile, and not the system's temp folder). With --data-dir / `CELER_DATA_DIR`, that folder.
fn updates_dir(app: &tauri::AppHandle) -> PathBuf {
    let base = data_dir_override()
        .or_else(|| app.path().app_local_data_dir().ok())
        .unwrap_or_else(|| app.state::<Arc<AppState>>().store.dir.clone());
    base.join(update::DOWNLOAD_SUBDIR)
}

/// Runs only when the user presses «Actualizar» in the update dialog.
#[tauri::command]
async fn update_download(app: tauri::AppHandle, url: String, name: String, sums_url: String) -> CmdResult<String> {
    let dir = updates_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let last = std::cell::Cell::new(0u64);
        update::download(&dir, &url, &name, &sums_url, |done, total| {
            if done - last.get() > 256 * 1024 || done == total {
                last.set(done);
                let _ = app.emit("update-download", DownloadProgress { done, total, what: String::new() });
            }
        })
        .map(|p| p.to_string_lossy().to_string())
    })
    .await
    .map_err(err)?
    .map_err(err)
}

/// Lanza el instalador descargado y cierra Celer (el instalador espera a que termine de cerrarse).
/// El front ya ha pasado por la guarda de cierre (transacciones abiertas, ediciones sin guardar).
#[tauri::command]
fn update_install(app: tauri::AppHandle, path: String, relaunch: bool) -> CmdResult<()> {
    update::launch_installer(&updates_dir(&app), std::path::Path::new(&path), relaunch).map_err(err)?;
    if !relaunch {
        // The window is already closing on its own.
        return Ok(());
    }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        app.exit(0);
    });
    Ok(())
}

// ───────────── Native open/save dialogs and the pointer (#220) ─────────────
//
// The dialog plugin shows the system's file dialog on a thread of its own, owned by the Celer window: Windows then
// joins that thread's input state with the window's, and the window's is already joined with WebView2's (its child
// window, in another process). The pointer's display counter is part of that shared state. WebView2 hides the
// pointer while the user types (Windows' «Ocultar el puntero mientras se escribe», on by default) by taking the
// counter below zero, and shows it again only when it sees the mouse move over the page. A dialog opened from the
// keyboard (the palette, Intro on a menu row, a shortcut) or right after typing inherits the hidden pointer: the
// mouse moves over the dialog, not the page, so nothing shows it again, and the pointer stays invisible over the
// dialog and, after it, over the app until it crosses the page. Two sync commands (they run on the main thread, the
// window's) bracket every native dialog in `api.ts`.

/// Shows the pointer of the main thread's input state: the shared counter raised back to zero, never above, so
/// WebView2's own hide and show stay balanced, and a visible pointer is left as it was.
#[cfg(windows)]
fn show_pointer() {
    use windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor;
    // ShowCursor returns the counter after the change: up from wherever it was until it reaches zero, and the one
    // step up from zero or more undone.
    unsafe {
        let mut count = ShowCursor(1);
        let mut steps = 1;
        while count < 0 && steps < 64 {
            count = ShowCursor(1);
            steps += 1;
        }
        if count > 0 {
            ShowCursor(0);
        }
    }
}

/// Before a native dialog: the pointer is shown, as the arrow, so the dialog has a visible pointer from the start.
#[tauri::command]
fn pointer_before_dialog() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{LoadCursorW, SetCursor, IDC_ARROW};
        show_pointer();
        unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW)) };
    }
}

/// After the dialog (a file chosen or cancelled): shown again (WebView2 may have hidden it meanwhile), then put back
/// where it is, which the system delivers as a mouse move, so WebView2 sees it over the page again and gives it the
/// shape of what is under it (text, a splitter, a link) instead of leaving the dialog's or none.
#[tauri::command]
fn pointer_after_dialog() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};
        show_pointer();
        let mut at = POINT { x: 0, y: 0 };
        if GetCursorPos(&mut at) != 0 {
            SetCursorPos(at.x, at.y);
        }
    }
}

// ───────────── MCP (asistentes de IA externos) ─────────────

#[tauri::command]
fn mcp_config_get(state: State<'_, Arc<AppState>>) -> mcp::McpConfig {
    mcp::load_config(&state.store)
}

#[tauri::command]
fn mcp_config_set(state: State<'_, Arc<AppState>>, config: mcp::McpConfig) -> CmdResult<()> {
    mcp::save_config(&state.store, config).map_err(err)
}

#[tauri::command]
fn mcp_audit(state: State<'_, Arc<AppState>>, limit: usize) -> Vec<mcp::AuditEntry> {
    mcp::read_audit(&state.store, limit)
}

#[tauri::command]
fn mcp_clear_audit(state: State<'_, Arc<AppState>>) -> CmdResult<()> {
    mcp::clear_audit(&state.store).map_err(err)
}

#[tauri::command]
fn mcp_client_info() -> mcp::ClientInfo {
    mcp::client_info()
}

#[tauri::command]
fn mcp_install_claude_desktop() -> CmdResult<String> {
    mcp::install_claude_desktop()
}

/// The status bar's MCP indicator: on or off, the clients registered (Windows and WSL) and the last call.
#[tauri::command(async)]
fn mcp_status(state: State<'_, Arc<AppState>>) -> mcp::McpStatus {
    mcp::status(&state.store)
}

/// The WSL distros, whether interop is on, the command for each and whether Celer is registered there. `check`:
/// also look into this stopped distro (which starts it).
#[tauri::command]
async fn mcp_wsl_info(check: Option<String>) -> CmdResult<mcp_wsl::WslInfo> {
    let exe = mcp::exe_path_pub();
    tauri::async_runtime::spawn_blocking(move || mcp_wsl::info(&exe, check.as_deref())).await.map_err(err)
}

/// Runs `claude mcp add` inside a distro (the interface showed the command and the user confirmed it).
#[tauri::command]
async fn mcp_wsl_register(distro: String) -> CmdResult<String> {
    let exe = mcp::exe_path_pub();
    tauri::async_runtime::spawn_blocking(move || mcp_wsl::register(&exe, &distro)).await.map_err(err)?
}

/// Ejecuta una herramienta MCP con los permisos actuales (sin exigir `enabled` y sin auditar).
/// Devuelve `{ isError, text, json }`: `text` es exactamente lo que recibiría el asistente.
#[tauri::command]
async fn mcp_test_tool(
    state: State<'_, Arc<AppState>>,
    name: String,
    args: serde_json::Value,
) -> CmdResult<serde_json::Value> {
    if !mcp::TOOL_NAMES.contains(&name.as_str()) {
        return Err(format!("Herramienta desconocida: {name}"));
    }
    Ok(state.mcp.call_tool(&name, &args).await.to_preview())
}

// ───────────── Clave de la API del asistente integrado ─────────────

const AI_KEY_ID: &str = "celer-ai-anthropic-key";

/// Solo en el almacén de credenciales del sistema: nunca se escribe en un fichero JSON
/// (a diferencia de `Store::set_password`, que tiene `secrets.json` como alternativa).
fn ai_key_entry() -> CmdResult<keyring::Entry> {
    keyring::Entry::new(store::keyring_service(), AI_KEY_ID).map_err(err)
}

#[tauri::command]
fn ai_key_get() -> Option<String> {
    store::keyring_get(AI_KEY_ID).filter(|k| !k.is_empty())
}

#[tauri::command]
fn ai_key_status() -> bool {
    ai_key_get().is_some()
}

#[tauri::command]
fn ai_key_set(key: String) -> CmdResult<()> {
    let entry = ai_key_entry()?;
    let key = key.trim();
    store::mark_deleted(AI_KEY_ID, key.is_empty());
    if key.is_empty() {
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(err(e)),
        }
    } else {
        entry.set_password(key).map_err(err)
    }
}

/// `celer --mcp`: servidor MCP por stdio, sin ventana. Devuelve el código de salida.
pub fn run_mcp() -> i32 {
    mcp::serve_stdio()
}

/// A data folder of its own instead of the usual one: `--data-dir <folder>` (or `--data-dir=<folder>`) on the command
/// line, else `CELER_DATA_DIR`, in any build. Tests and a portable copy on a USB stick run this way without touching
/// an installed Celer: with it the app also uses its own credential store service ("Celer-dev"), its own WebView2
/// profile (`<folder>\webview`) and no single-instance guard.
pub(crate) fn data_dir_override() -> Option<std::path::PathBuf> {
    static DIR: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    DIR.get_or_init(|| data_dir_from(std::env::args().skip(1), std::env::var_os("CELER_DATA_DIR"))).clone()
}

fn data_dir_from(args: impl Iterator<Item = String>, env: Option<std::ffi::OsString>) -> Option<std::path::PathBuf> {
    let mut args = args;
    while let Some(a) = args.next() {
        let value = match a.strip_prefix("--data-dir") {
            Some("") => args.next(),
            Some(v) => match v.strip_prefix('=') {
                Some(v) => Some(v.to_string()),
                None => continue,
            },
            None => continue,
        };
        if let Some(v) = value.filter(|v| !v.trim().is_empty()) {
            return Some(std::path::PathBuf::from(v.trim()));
        }
    }
    env.filter(|v| !v.is_empty()).map(std::path::PathBuf::from)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Its own WebView2 profile next to its data, unless the caller chose one (dev/run-desktop.ps1 does).
    if let Some(dir) = data_dir_override() {
        if std::env::var_os("WEBVIEW2_USER_DATA_FOLDER").is_none() {
            std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", dir.join("webview"));
        }
    }
    let mut builder = tauri::Builder::default();
    // One Celer per data folder: a second launch raises the running one and exits, since it would write
    // connections.json and workspace.json over the first one's changes. The guard is keyed on the app identifier,
    // so a copy on its own data folder (--data-dir / CELER_DATA_DIR) skips it to run next to an installed Celer, unless
    // CELER_SINGLE_INSTANCE asks for it (to test the guard).
    if data_dir_override().is_none() || std::env::var_os("CELER_SINGLE_INSTANCE").is_some() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| windows::raise_last(app)));
    }
    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let dir = data_dir_override().unwrap_or_else(|| {
                app.path()
                    .app_data_dir()
                    .unwrap_or_else(|_| std::env::temp_dir().join("celer"))
            });
            // Panics and errors from here on go to <data>/logs (Ayuda › Registro de errores).
            errlog::init(&dir);
            let store = Store::new(dir.clone());
            apply_history_retention(&store);
            let mut conns = store.load_connections();
            move_inline_passwords(&store, &mut conns);
            let mcp = mcp::McpServer::new(dir.clone(), true);
            // The window starts hidden and the UI shows it after its first paint (no white flash).
            // Safety net: show it anyway if the UI has not done so shortly after start.
            if let Some(window) = app.get_webview_window("main") {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    if !window.is_visible().unwrap_or(true) {
                        let _ = window.show();
                    }
                });
            }
            app.manage(Arc::new(AppState {
                store,
                conns: Mutex::new(conns),
                sessions: Sessions::default(),
                trash: Mutex::new(HashMap::new()),
                mcp,
                files: Mutex::new(()),
                exports: Mutex::new(HashMap::new()),
            }));
            app.manage(windows::Windows::default());
            // The channel `celer --mcp` uses for the tools that act in the app (they check the permissions first).
            let pending = Arc::new(mcp_app::Pending::default());
            app.manage(pending.clone());
            let handler = Arc::new(windows::McpAppHandler { app: app.handle().clone(), pending });
            if let Err(e) = mcp_app::start(&dir, handler) {
                eprintln!("celer: no se pudo abrir el canal local para MCP: {e}");
            }
            Ok(())
        })
        .on_window_event(windows::on_event)
        .invoke_handler(tauri::generate_handler![
            pointer_before_dialog,
            pointer_after_dialog,
            list_connections,
            connections_problem,
            save_connection,
            reorder_connections,
            delete_connection,
            restore_connection,
            duplicate_connection,
            test_connection,
            ssh_host_key,
            ssh_trust_host_key,
            set_session_ssh_password,
            export_secrets,
            open_secrets,
            open_session,
            check_session,
            keep_alive_session,
            close_session,
            close_connection_sessions,
            sheet_open,
            sheet_cancel,
            sheet_rows,
            sheet_close,
            execute,
            fetch,
            close_cursor,
            cancel,
            session_progress,
            set_autocommit,
            commit,
            rollback,
            meta_children,
            schema_foreign_keys,
            table_columns,
            object_ddl,
            completion,
            list_databases,
            use_database,
            object_sql,
            quote_idents,
            export_query,
            export_grid_rows,
            row_history,
            add_history,
            get_history,
            clear_history,
            set_history_retention,
            load_json,
            save_json,
            read_text_file,
            write_text_file,
            finish_text_file,
            odbc_drivers,
            odbc_dsns,
            ibm_driver_status,
            ibm_driver_download,
            informix_drivers,
            jdbc_download,
            jdbc_check,
            jdbc_prewarm,
            driver_download_cancel,
            app_info,
            desktop_notify,
            error_log_add,
            error_log_list,
            error_log_clear,
            error_log_path,
            report_save_images,
            report_token_status,
            report_token_set,
            report_create_issue,
            migration_sources,
            migration_dbeaver_credentials,
            update_check,
            update_download,
            update_install,
            mcp_config_get,
            mcp_config_set,
            mcp_audit,
            mcp_clear_audit,
            mcp_client_info,
            mcp_install_claude_desktop,
            mcp_status,
            mcp_wsl_info,
            mcp_wsl_register,
            mcp_test_tool,
            ai_key_status,
            ai_key_set,
            ai_key_get,
            windows::window_open,
            windows::window_inbox,
            windows::window_post,
            windows::window_list,
            windows::window_layout_load,
            windows::window_report,
            windows::window_forget,
            windows::window_screen,
            windows::window_place,
            windows::window_raise,
            windows::window_quit,
            windows::tab_drag_start,
            windows::tab_drag_claim,
            windows::tab_drag_end,
            windows::mcp_app_reply,
        ])
        .build(tauri::generate_context!())
        .expect("error al iniciar Celer")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                if let Some(state) = app.try_state::<Arc<AppState>>() {
                    mcp_app::stop(&state.store.dir);
                }
            }
        });
}
