//! Microsoft Entra ID (Azure AD) sign-in for SQL Server / Azure SQL, Azure Database for PostgreSQL and MySQL.
//!
//! The server takes an OAuth2 access token instead of a password: SQL Server through the TDS federated login
//! (tiberius `AuthMethod::aad_token`), PostgreSQL and MySQL as the password of the connection. Every driver calls
//! [`apply`] each time it opens a connection, so a session that outlives its token (they last about an hour) signs in
//! again on its own, silently when it can.
//!
//! Methods (`ConnConfig::auth_method`):
//! - `entra-auto`: the cached token, else the refresh token kept in the system's credential store, else the
//!   system browser (authorization code + PKCE on a loopback port). A browser already signed in to the account (Windows
//!   work or school account) goes through without typing anything.
//! - `entra-password`: user and password of the account (ROPC). It fails when the account needs MFA.
//! - `entra-sp`: a service principal (client id + secret in the password field).
//! - `entra-cli`: the token of `az account get-access-token`.
//! - `entra-token`: an access token pasted in the password field.
//!
//! No crate is added: HTTP is `ureq`, the PKCE challenge is `sha2`, the loopback listener is `std`.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, bail, Result};
use parking_lot::Mutex;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::model::{ConnConfig, DbKind};

/// The public client of Azure CLI: Microsoft registered it with the loopback redirect and the database scopes, so
/// the browser sign-in works without registering an app. A connection can use its own (`entra_client_id`).
pub const DEFAULT_CLIENT_ID: &str = "04b07795-8ddb-461a-bbee-02f9e1bf7b46";

/// How long the browser sign-in is waited for.
const LOGIN_WAIT: Duration = Duration::from_secs(180);
/// A cached token that expires within this time is renewed.
const SAFETY: Duration = Duration::from_secs(300);

/// The MCP server has nobody to look at a browser: it only signs in silently.
static BROWSER_ALLOWED: AtomicBool = AtomicBool::new(true);

pub fn allow_browser(on: bool) {
    BROWSER_ALLOWED.store(on, Ordering::SeqCst);
}

/// The audience of the token for each engine.
pub fn scope_for(kind: DbKind) -> Result<&'static str> {
    match kind {
        DbKind::Mssql => Ok("https://database.windows.net/.default"),
        DbKind::Postgres | DbKind::Mysql => Ok("https://ossrdbms-aad.database.windows.net/.default"),
        _ => bail!("Microsoft Entra ID solo está disponible para SQL Server, PostgreSQL y MySQL"),
    }
}

/// Signs in (or renews) and puts the token where the engine reads it: `aad_token` for SQL Server, the password for
/// PostgreSQL and MySQL. Call it on a copy: the password of a service principal or of the account stays in the
/// original. Without a user, PostgreSQL and MySQL take the account's name from the token.
pub fn apply(cfg: &mut ConnConfig) -> Result<()> {
    if !cfg.uses_entra() {
        return Ok(());
    }
    let token = acquire(cfg)?;
    match cfg.kind {
        DbKind::Mssql => cfg.aad_token = Some(token),
        _ => {
            if cfg.user.trim().is_empty() {
                if let Some(user) = jwt_user(&token) {
                    cfg.user = user;
                }
            }
            cfg.password = Some(token);
        }
    }
    Ok(())
}

/// Forgets what is kept for a connection (it was deleted): the cached tokens and the refresh token in the store.
pub fn forget(id: &str) {
    if id.is_empty() {
        return;
    }
    let prefix = format!("{id}|");
    cache().lock().retain(|k, _| !k.starts_with(&prefix));
    crate::store::secret_forget(&vault_account(id));
}

// ───────────── cache ─────────────

struct Cached {
    access: String,
    expires: Instant,
    refresh: Option<String>,
}

fn cache() -> &'static Mutex<HashMap<String, Cached>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Cached>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// One sign-in at a time: sessions that open together (a tree, a console and a tab) share one browser window.
fn login_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn vault_account(id: &str) -> String {
    format!("{id}#entra")
}

fn client_id(cfg: &ConnConfig) -> String {
    let c = cfg.entra_client_id.trim();
    if c.is_empty() {
        DEFAULT_CLIENT_ID.to_string()
    } else {
        c.to_string()
    }
}

/// `https://login.microsoftonline.com/<tenant>`; `CELER_ENTRA_AUTHORITY` replaces the host (tests, sovereign clouds).
fn authority(cfg: &ConnConfig) -> String {
    let base = std::env::var("CELER_ENTRA_AUTHORITY").ok().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "https://login.microsoftonline.com".into());
    let tenant = cfg.entra_tenant.trim();
    format!("{}/{}", base.trim_end_matches('/'), if tenant.is_empty() { "organizations" } else { tenant })
}

/// Who the tokens were issued to: a refresh token is only reused for the same tenant, client, account and method.
fn fingerprint(cfg: &ConnConfig) -> String {
    format!("{}|{}|{}|{}", authority(cfg), client_id(cfg), cfg.user.trim(), cfg.auth_method)
}

fn cache_key(cfg: &ConnConfig, scope: &str) -> String {
    format!("{}|{}|{}", cfg.id, scope, fingerprint(cfg))
}

fn cached(key: &str) -> Option<String> {
    let map = cache().lock();
    let c = map.get(key)?;
    if c.expires > Instant::now() + SAFETY {
        Some(c.access.clone())
    } else {
        None
    }
}

fn stored_refresh(cfg: &ConnConfig, key: &str) -> Option<String> {
    let hit = cache().lock().get(key).and_then(|c| c.refresh.clone());
    if hit.is_some() {
        return hit;
    }
    if cfg.id.is_empty() {
        return None;
    }
    let raw = crate::store::secret_read(&vault_account(&cfg.id))?;
    let (fp, refresh) = raw.split_once('\u{1}')?;
    if fp == fingerprint(cfg) && !refresh.is_empty() {
        Some(refresh.to_string())
    } else {
        None
    }
}

fn remember(cfg: &ConnConfig, key: &str, grant: &Grant) {
    cache().lock().insert(key.to_string(), Cached { access: grant.access.clone(), expires: Instant::now() + grant.expires_in, refresh: grant.refresh.clone() });
    if let (Some(refresh), false) = (&grant.refresh, cfg.id.is_empty()) {
        // If the store does not take it, the next run signs in again: nothing else depends on it.
        let _ = crate::store::secret_write(&vault_account(&cfg.id), &format!("{}\u{1}{refresh}", fingerprint(cfg)));
    }
}

fn drop_refresh(cfg: &ConnConfig, key: &str) {
    if let Some(c) = cache().lock().get_mut(key) {
        c.refresh = None;
    }
    if !cfg.id.is_empty() {
        crate::store::secret_forget(&vault_account(&cfg.id));
    }
}

// ───────────── acquiring ─────────────

struct Grant {
    access: String,
    refresh: Option<String>,
    expires_in: Duration,
}

fn acquire(cfg: &ConnConfig) -> Result<String> {
    let scope = scope_for(cfg.kind)?;
    if cfg.auth_method == "entra-token" {
        let token = cfg.password.clone().unwrap_or_default();
        if token.trim().is_empty() {
            bail!("Pega el token de acceso de Microsoft Entra ID en el campo de contraseña");
        }
        return Ok(token.trim().to_string());
    }
    let key = cache_key(cfg, scope);
    if let Some(token) = cached(&key) {
        return Ok(token);
    }
    let _one_at_a_time = login_lock().lock();
    // Another session may have signed in while this one waited.
    if let Some(token) = cached(&key) {
        return Ok(token);
    }
    let grant = match cfg.auth_method.as_str() {
        "entra-cli" => cli_grant(cfg, scope)?,
        "entra-sp" => service_principal_grant(cfg, scope)?,
        "entra-password" => match silent_grant(cfg, scope, &key) {
            Some(g) => g,
            None => password_grant(cfg, scope)?,
        },
        _ => match silent_grant(cfg, scope, &key) {
            Some(g) => g,
            None => interactive_grant(cfg, scope)?,
        },
    };
    remember(cfg, &key, &grant);
    Ok(grant.access)
}

/// A new token from the refresh token, if there is one and Entra still takes it.
fn silent_grant(cfg: &ConnConfig, scope: &str, key: &str) -> Option<Grant> {
    let refresh = stored_refresh(cfg, key)?;
    let url = format!("{}/oauth2/v2.0/token", authority(cfg));
    let scope = format!("{scope} offline_access");
    let client = client_id(cfg);
    let sent = post_form(
        &url,
        &[("client_id", client.as_str()), ("grant_type", "refresh_token"), ("refresh_token", refresh.as_str()), ("scope", scope.as_str())],
    )
    .and_then(|v| grant_from(&v));
    match sent {
        Ok(mut g) => {
            // Entra may not send a new refresh token: the old one still serves.
            if g.refresh.is_none() {
                g.refresh = Some(refresh);
            }
            Some(g)
        }
        Err(_) => {
            drop_refresh(cfg, key);
            None
        }
    }
}

fn interactive_grant(cfg: &ConnConfig, scope: &str) -> Result<Grant> {
    if !BROWSER_ALLOWED.load(Ordering::SeqCst) {
        bail!("La sesión de Microsoft Entra ID ha caducado: abre Celer, conecta una vez para iniciar sesión y vuelve a intentarlo");
    }
    browser_grant(&authority(cfg), &client_id(cfg), scope, cfg.user.trim(), &open_browser)
}

fn password_grant(cfg: &ConnConfig, scope: &str) -> Result<Grant> {
    let user = cfg.user.trim();
    let password = cfg.password.clone().unwrap_or_default();
    if user.is_empty() || password.is_empty() {
        bail!("Indica el usuario y la contraseña de la cuenta de Microsoft Entra ID");
    }
    let url = format!("{}/oauth2/v2.0/token", authority(cfg));
    let scope = format!("{scope} offline_access");
    let client = client_id(cfg);
    let v = post_form(
        &url,
        &[("client_id", client.as_str()), ("grant_type", "password"), ("username", user), ("password", password.as_str()), ("scope", scope.as_str())],
    )?;
    grant_from(&v).map_err(|e| {
        let text = e.to_string();
        if text.contains("AADSTS50076") || text.contains("AADSTS50079") || text.contains("AADSTS50158") || text.contains("AADSTS53003") {
            anyhow!("{text}. La cuenta exige verificación adicional (MFA o acceso condicional): usa «Entra ID (navegador)»")
        } else {
            e
        }
    })
}

fn service_principal_grant(cfg: &ConnConfig, scope: &str) -> Result<Grant> {
    let client = cfg.entra_client_id.trim();
    let tenant = cfg.entra_tenant.trim();
    let secret = cfg.password.clone().unwrap_or_default();
    if client.is_empty() || tenant.is_empty() || secret.is_empty() {
        bail!("Un service principal necesita tenant, id de aplicación (cliente) y secreto (en el campo de contraseña)");
    }
    let url = format!("{}/oauth2/v2.0/token", authority(cfg));
    let v = post_form(&url, &[("client_id", client), ("grant_type", "client_credentials"), ("client_secret", secret.as_str()), ("scope", scope)])?;
    grant_from(&v)
}

/// `az account get-access-token`: whatever account Azure CLI is signed in with.
fn cli_grant(cfg: &ConnConfig, scope: &str) -> Result<Grant> {
    let resource = scope.trim_end_matches("/.default");
    let tenant = cfg.entra_tenant.trim();
    let mut args: Vec<&str> = vec!["account", "get-access-token", "--resource", resource, "--query", "accessToken", "-o", "tsv"];
    if !tenant.is_empty() {
        args.push("--tenant");
        args.push(tenant);
    }
    let run = |args: &[&str]| run_az(args).map_err(|e| anyhow!("No se pudo ejecutar Azure CLI (az): {e}. Instálalo y vuelve a intentarlo"));
    let mut out = run(&args[..])?;
    // No session (or an expired one): sign in with `az login` and ask again, once. Any other failure (a resource that
    // the tenant does not have, no access to the subscription...) is not fixed by signing in, so it is reported as is.
    if !out.status.success() && az_needs_login(&String::from_utf8_lossy(&out.stderr)) && BROWSER_ALLOWED.load(Ordering::SeqCst) {
        az_login(tenant)?;
        out = run(&args[..])?;
    }
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let first = err.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("error desconocido");
        bail!("Azure CLI no dio un token: {first}");
    }
    let token = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if token.is_empty() {
        bail!("Azure CLI no devolvió ningún token");
    }
    let secs = jwt_remaining(&token).unwrap_or(1800);
    Ok(Grant { access: token, refresh: None, expires_in: Duration::from_secs(secs) })
}

/// `az` as a child process without a console window and without a terminal to read from.
#[cfg(windows)]
fn az_command(args: &[&str]) -> Command {
    use std::os::windows::process::CommandExt;
    let mut c = Command::new("cmd");
    c.args(["/C", "az"]).args(args).stdin(Stdio::null()).creation_flags(0x0800_0000);
    c
}

#[cfg(not(windows))]
fn az_command(args: &[&str]) -> Command {
    let mut c = Command::new("az");
    c.args(args).stdin(Stdio::null());
    c
}

fn run_az(args: &[&str]) -> std::io::Result<std::process::Output> {
    az_command(args).output()
}

/// The failure of `az account get-access-token` that signing in fixes: no account, an expired session or a login that
/// needs the user (MFA, a changed password...).
fn az_needs_login(stderr: &str) -> bool {
    let e = stderr.to_lowercase();
    ["az login", "interactive authentication is needed", "aadsts70043", "aadsts700082", "aadsts50173", "aadsts50076", "aadsts50079"]
        .iter()
        .any(|m| e.contains(m))
}

/// `az login` for this machine (it opens the system browser, like running it in a terminal). Waits for it up to
/// `LOGIN_WAIT`.
fn az_login(tenant: &str) -> Result<()> {
    let mut args: Vec<&str> = vec!["login", "--only-show-errors"];
    if !tenant.is_empty() {
        args.push("--tenant");
        args.push(tenant);
    }
    let mut child = az_command(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| anyhow!("No se pudo ejecutar Azure CLI (az login): {e}"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => bail!("«az login» no terminó correctamente: inicia sesión en el navegador con tu cuenta y vuelve a intentarlo"),
            Ok(None) => {}
            Err(e) => bail!("No se pudo esperar a «az login»: {e}"),
        }
        if started.elapsed() > LOGIN_WAIT {
            let _ = child.kill();
            let _ = child.wait();
            bail!("«az login» no terminó en {} s: no se inició sesión en el navegador", LOGIN_WAIT.as_secs());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

// ───────────── browser sign-in (authorization code + PKCE) ─────────────

/// Opens `authorize`, waits for the redirect on a loopback port and exchanges the code. `open` shows the URL to the
/// user (the system browser; a test stands in for it).
fn browser_grant(authority: &str, client: &str, scope: &str, hint: &str, open: &dyn Fn(&str) -> bool) -> Result<Grant> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| anyhow!("No se pudo abrir un puerto local para el inicio de sesión: {e}"))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let redirect = format!("http://localhost:{port}");
    let verifier = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let state = uuid::Uuid::new_v4().simple().to_string();
    let scope = format!("{scope} offline_access");
    let mut url = format!(
        "{authority}/oauth2/v2.0/authorize?client_id={}&response_type=code&redirect_uri={}&response_mode=query&scope={}&state={}&code_challenge={}&code_challenge_method=S256",
        pct_encode(client),
        pct_encode(&redirect),
        pct_encode(&scope),
        state,
        pkce_challenge(&verifier)
    );
    if !hint.is_empty() {
        url.push_str(&format!("&login_hint={}", pct_encode(hint)));
    }
    if !open(&url) {
        bail!("No se pudo abrir el navegador para iniciar sesión. Usa otro método de Microsoft Entra ID (usuario y contraseña, Azure CLI o token)");
    }
    let deadline = Instant::now() + LOGIN_WAIT;
    let params = loop {
        if Instant::now() > deadline {
            bail!("Se agotó el tiempo esperando el inicio de sesión en el navegador (3 minutos)");
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(p) = read_callback(stream) {
                    break p;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => bail!("Error esperando el inicio de sesión: {e}"),
        }
    };
    if let Some(error) = params.get("error") {
        let detail = params.get("error_description").map(|d| first_line(d)).unwrap_or_default();
        bail!("Microsoft Entra ID rechazó el inicio de sesión ({error}): {detail}");
    }
    if params.get("state").map(String::as_str) != Some(state.as_str()) {
        bail!("La respuesta del inicio de sesión no corresponde a esta petición");
    }
    let code = params.get("code").cloned().unwrap_or_default();
    let v = post_form(
        &format!("{authority}/oauth2/v2.0/token"),
        &[
            ("client_id", client),
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", redirect.as_str()),
            ("code_verifier", verifier.as_str()),
            ("scope", scope.as_str()),
        ],
    )?;
    grant_from(&v)
}

/// The query of the first request that carries the answer (`code` or `error`); the browser's other requests
/// (favicon…) get a 404 and are ignored.
fn read_callback(mut stream: TcpStream) -> Option<HashMap<String, String>> {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 2048];
    while buf.len() < 16_384 && !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let text = String::from_utf8_lossy(&buf).to_string();
    let target = text.lines().next().and_then(|l| l.strip_prefix("GET ")).and_then(|l| l.split(' ').next()).unwrap_or("");
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let params = parse_query(query);
    if params.contains_key("code") {
        reply(&mut stream, "200 OK", "Sesión iniciada en Celer. Ya puedes cerrar esta pestaña.");
        Some(params)
    } else if params.contains_key("error") {
        reply(&mut stream, "200 OK", "No se pudo iniciar sesión. Vuelve a Celer para ver el motivo.");
        Some(params)
    } else {
        reply(&mut stream, "404 Not Found", "No encontrado");
        None
    }
}

fn reply(stream: &mut TcpStream, status: &str, message: &str) {
    let body = format!("<!doctype html><html><head><meta charset=\"utf-8\"><title>Celer</title></head><body style=\"font-family:sans-serif;text-align:center;margin-top:20vh\"><h2>{message}</h2></body></html>");
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

#[cfg(windows)]
fn open_browser(url: &str) -> bool {
    use std::os::windows::process::CommandExt;
    Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).creation_flags(0x0800_0000).spawn().is_ok()
}

#[cfg(target_os = "macos")]
fn open_browser(url: &str) -> bool {
    Command::new("open").arg(url).spawn().is_ok()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn open_browser(url: &str) -> bool {
    Command::new("xdg-open").arg(url).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().is_ok()
}

// ───────────── HTTP and parsing ─────────────

fn agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        // Entra answers errors with a 400 and a JSON body that says why: it is read like any answer.
        .http_status_as_error(false)
        .user_agent(format!("Celer/{}", env!("CARGO_PKG_VERSION")))
        .build();
    ureq::Agent::new_with_config(config)
}

fn post_form(url: &str, fields: &[(&str, &str)]) -> Result<Value> {
    let body = fields.iter().map(|(k, v)| format!("{}={}", pct_encode(k), pct_encode(v))).collect::<Vec<_>>().join("&");
    let request = ureq::http::Request::builder()
        .method("POST")
        .uri(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .body(body)
        .map_err(|e| anyhow!("Petición no válida a Microsoft Entra ID: {e}"))?;
    let mut resp = agent().run(request).map_err(|e| match e {
        ureq::Error::Timeout(_) => anyhow!("Microsoft Entra ID no ha respondido a tiempo"),
        other => anyhow!("Sin conexión con Microsoft Entra ID ({other})"),
    })?;
    let text = resp.body_mut().with_config().limit(1 << 20).read_to_string().unwrap_or_default();
    serde_json::from_str(&text).map_err(|_| anyhow!("Microsoft Entra ID respondió con algo que no se entiende (código {})", resp.status().as_u16()))
}

fn grant_from(v: &Value) -> Result<Grant> {
    if let Some(error) = v.get("error").and_then(Value::as_str) {
        let detail = v.get("error_description").and_then(Value::as_str).map(first_line).unwrap_or_default();
        bail!("Microsoft Entra ID: {}", if detail.is_empty() { error.to_string() } else { detail });
    }
    let access = v
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Microsoft Entra ID no devolvió un token de acceso"))?;
    let secs = match v.get("expires_in") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.parse().ok(),
        _ => None,
    }
    .or_else(|| jwt_remaining(access))
    .unwrap_or(3000);
    let refresh = v.get("refresh_token").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
    Ok(Grant { access: access.to_string(), refresh, expires_in: Duration::from_secs(secs) })
}

/// Entra's descriptions go on for several lines (trace id, timestamp): the first one says it.
fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").trim().chars().take(300).collect()
}

fn pkce_challenge(verifier: &str) -> String {
    b64url(&Sha256::digest(verifier.as_bytes()))
}

fn b64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len() * 4 / 3 + 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[((n >> 6) & 63) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[(n & 63) as usize] as char);
        }
    }
    out
}

fn b64url_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for c in text.trim_end_matches('=').bytes() {
        let v: u32 = match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a') as u32 + 26,
            b'0'..=b'9' => (c - b'0') as u32 + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }
    Some(out)
}

fn pct_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn pct_decode(text: &str) -> String {
    let b = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(v) => {
                        out.push(v);
                        i += 2;
                    }
                    None => out.push(b'%'),
                }
            }
            other => out.push(other),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn parse_query(query: &str) -> HashMap<String, String> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (pct_decode(k), pct_decode(v)),
            None => (pct_decode(p), String::new()),
        })
        .collect()
}

fn jwt_claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    serde_json::from_slice(&b64url_decode(payload)?).ok()
}

/// Seconds the token has left, from its `exp` claim.
fn jwt_remaining(token: &str) -> Option<u64> {
    let exp = jwt_claims(token)?.get("exp")?.as_u64()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(exp.saturating_sub(now))
}

/// The account's name in the token (what PostgreSQL and MySQL take as the user).
fn jwt_user(token: &str) -> Option<String> {
    let claims = jwt_claims(token)?;
    ["upn", "preferred_username", "unique_name", "appid"]
        .iter()
        .find_map(|k| claims.get(*k).and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread;

    /// RFC 7636, appendix B.
    #[test]
    fn az_login_only_when_signing_in_helps() {
        assert!(az_needs_login("ERROR: Please run 'az login' to setup account."));
        assert!(az_needs_login("ERROR: AADSTS70043: The refresh token has expired due to inactivity."));
        assert!(az_needs_login("Interactive authentication is needed. Please run: az login --scope x"));
        // The tenant has no such resource: signing in again would not change it.
        assert!(!az_needs_login("ERROR: V2Error: invalid_resource AADSTS500011: The resource principal named https://ossrdbms-aad.windows.net was not found in the tenant"));
        assert!(!az_needs_login(""));
    }

    #[test]
    fn pkce_challenge_matches_the_rfc_vector() {
        assert_eq!(pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn base64url_round_trips() {
        for s in ["", "f", "fo", "foo", "foob", "fooba", "foobar", "{\"exp\":1700000000}"] {
            assert_eq!(b64url_decode(&b64url(s.as_bytes())).unwrap(), s.as_bytes(), "{s}");
        }
        assert_eq!(b64url(b"foobar"), "Zm9vYmFy");
        assert_eq!(b64url(&[0xfb, 0xff]), "-_8");
        assert!(b64url_decode("a*b").is_none());
    }

    #[test]
    fn percent_encoding_round_trips() {
        assert_eq!(pct_encode("a b&c=é/~"), "a%20b%26c%3D%C3%A9%2F~");
        assert_eq!(pct_decode("a%20b%26c%3D%C3%A9%2F~+x"), "a b&c=é/~ x");
        assert_eq!(pct_decode("100%"), "100%");
        let q = parse_query("code=a%2Bb&state=xyz&flag");
        assert_eq!(q["code"], "a+b");
        assert_eq!(q["state"], "xyz");
        assert_eq!(q["flag"], "");
    }

    #[test]
    fn each_engine_has_its_audience() {
        assert_eq!(scope_for(DbKind::Mssql).unwrap(), "https://database.windows.net/.default");
        assert_eq!(scope_for(DbKind::Postgres).unwrap(), "https://ossrdbms-aad.database.windows.net/.default");
        assert_eq!(scope_for(DbKind::Mysql).unwrap(), "https://ossrdbms-aad.database.windows.net/.default");
        assert!(scope_for(DbKind::Sqlite).is_err());
    }

    fn token_with(claims: &str) -> String {
        format!("{}.{}.sig", b64url(b"{\"alg\":\"none\"}"), b64url(claims.as_bytes()))
    }

    #[test]
    fn the_token_says_how_long_it_lasts_and_who_it_is() {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let t = token_with(&format!("{{\"exp\":{},\"upn\":\"ana@contoso.com\",\"preferred_username\":\"x\"}}", now + 1000));
        let left = jwt_remaining(&t).unwrap();
        assert!((990..=1000).contains(&left), "{left}");
        assert_eq!(jwt_user(&t).as_deref(), Some("ana@contoso.com"));
        assert_eq!(jwt_user(&token_with("{\"preferred_username\":\"bob@contoso.com\"}")).as_deref(), Some("bob@contoso.com"));
        assert!(jwt_remaining("not-a-token").is_none());
    }

    #[test]
    fn a_grant_reads_numbers_and_texts_and_explains_errors() {
        let g = grant_from(&serde_json::json!({"access_token": "AT", "refresh_token": "RT", "expires_in": 3599})).unwrap();
        assert_eq!((g.access.as_str(), g.refresh.as_deref(), g.expires_in.as_secs()), ("AT", Some("RT"), 3599));
        let g = grant_from(&serde_json::json!({"access_token": "AT", "expires_in": "120"})).unwrap();
        assert_eq!((g.refresh, g.expires_in.as_secs()), (None, 120));
        let e = grant_from(&serde_json::json!({"error": "invalid_grant", "error_description": "AADSTS70000: bad\r\nTrace ID: 1"})).err().unwrap();
        assert_eq!(e.to_string(), "Microsoft Entra ID: AADSTS70000: bad");
        assert!(grant_from(&serde_json::json!({})).is_err());
    }

    #[test]
    fn only_the_entra_methods_of_the_three_engines_use_it() {
        let mut c = ConnConfig { kind: DbKind::Mssql, ..Default::default() };
        assert!(!c.uses_entra());
        c.auth_method = "entra-auto".into();
        assert!(c.uses_entra());
        c.kind = DbKind::Sqlite;
        assert!(!c.uses_entra());
        c.kind = DbKind::Postgres;
        assert!(c.uses_entra());
    }

    #[test]
    fn a_pasted_token_goes_where_the_engine_reads_it() {
        let mut c = ConnConfig { kind: DbKind::Mssql, auth_method: "entra-token".into(), password: Some(" T1 ".into()), ..Default::default() };
        apply(&mut c).unwrap();
        assert_eq!(c.aad_token.as_deref(), Some("T1"));
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let jwt = token_with(&format!("{{\"exp\":{},\"upn\":\"ana@contoso.com\"}}", now + 3000));
        let mut p = ConnConfig { kind: DbKind::Postgres, auth_method: "entra-token".into(), password: Some(jwt.clone()), ..Default::default() };
        apply(&mut p).unwrap();
        assert_eq!(p.password.as_deref(), Some(jwt.as_str()));
        assert_eq!(p.user, "ana@contoso.com", "the account comes from the token when the user is empty");
        let mut empty = ConnConfig { kind: DbKind::Mysql, auth_method: "entra-token".into(), ..Default::default() };
        assert!(apply(&mut empty).is_err());
    }

    /// A token endpoint on a loopback port: answers each request with the next JSON and returns what it received.
    fn mock_token_endpoint(answers: Vec<String>) -> (String, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let authority = format!("http://127.0.0.1:{}/contoso", listener.local_addr().unwrap().port());
        let handle = thread::spawn(move || {
            let mut seen = Vec::new();
            for answer in answers {
                let (mut stream, _) = listener.accept().unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
                let mut buf: Vec<u8> = Vec::new();
                let mut chunk = [0u8; 4096];
                loop {
                    let n = stream.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    let text = String::from_utf8_lossy(&buf).to_string();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let len = head
                            .lines()
                            .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").and_then(|v| v.trim().parse::<usize>().ok()))
                            .unwrap_or(0);
                        if body.len() >= len {
                            break;
                        }
                    }
                }
                seen.push(String::from_utf8_lossy(&buf).to_string());
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", answer.len());
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(answer.as_bytes()).unwrap();
            }
            seen
        });
        (authority, handle)
    }

    #[test]
    fn the_browser_sign_in_exchanges_the_code_with_pkce() {
        let (authority, server) = mock_token_endpoint(vec![r#"{"access_token":"AT","refresh_token":"RT","expires_in":3599}"#.to_string()]);
        // The "browser": reads the redirect and the state out of the URL and calls the loopback like Entra would.
        let url_seen = std::sync::Arc::new(Mutex::new(String::new()));
        let url_copy = url_seen.clone();
        let open = move |url: &str| {
            *url_copy.lock() = url.to_string();
            let query = url.split_once('?').map(|(_, q)| q).unwrap_or("").to_string();
            let params = parse_query(&query);
            let redirect = params["redirect_uri"].clone();
            let state = params["state"].clone();
            let port: u16 = redirect.rsplit(':').next().unwrap().parse().unwrap();
            thread::spawn(move || {
                // The favicon request comes first and must be ignored.
                for target in ["/favicon.ico".to_string(), format!("/?code=the-code&state={state}")] {
                    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
                    s.write_all(format!("GET {target} HTTP/1.1\r\nHost: localhost\r\n\r\n").as_bytes()).unwrap();
                    let mut answer = String::new();
                    let _ = s.read_to_string(&mut answer);
                }
            });
            true
        };
        let g = browser_grant(&authority, "client-1", "https://database.windows.net/.default", "ana@contoso.com", &open).unwrap();
        assert_eq!((g.access.as_str(), g.refresh.as_deref()), ("AT", Some("RT")));
        let url = url_seen.lock().clone();
        let q = parse_query(url.split_once('?').unwrap().1);
        assert!(url.starts_with(&format!("{authority}/oauth2/v2.0/authorize?")), "{url}");
        assert_eq!(q["client_id"], "client-1");
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["login_hint"], "ana@contoso.com");
        assert_eq!(q["scope"], "https://database.windows.net/.default offline_access");
        let requests = server.join().unwrap();
        let body = requests[0].split_once("\r\n\r\n").unwrap().1;
        let form = parse_query(body);
        assert_eq!(form["grant_type"], "authorization_code");
        assert_eq!(form["code"], "the-code");
        assert_eq!(form["client_id"], "client-1");
        assert!(form["redirect_uri"].starts_with("http://localhost:"));
        assert_eq!(pkce_challenge(&form["code_verifier"]), q["code_challenge"], "the verifier sent matches the challenge announced");
    }

    #[test]
    fn a_sign_in_with_another_state_is_refused() {
        let (authority, _server) = mock_token_endpoint(vec![]);
        let open = |url: &str| {
            let params = parse_query(url.split_once('?').unwrap().1);
            let port: u16 = params["redirect_uri"].rsplit(':').next().unwrap().parse().unwrap();
            thread::spawn(move || {
                let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
                s.write_all(b"GET /?code=x&state=forged HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
                let mut answer = String::new();
                let _ = s.read_to_string(&mut answer);
            });
            true
        };
        let e = browser_grant(&authority, "c", "https://database.windows.net/.default", "", &open).err().unwrap();
        assert!(e.to_string().contains("no corresponde"), "{e}");
    }

    #[test]
    fn a_refused_sign_in_says_why() {
        let (authority, _server) = mock_token_endpoint(vec![]);
        let open = |url: &str| {
            let params = parse_query(url.split_once('?').unwrap().1);
            let port: u16 = params["redirect_uri"].rsplit(':').next().unwrap().parse().unwrap();
            thread::spawn(move || {
                let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
                s.write_all(b"GET /?error=access_denied&error_description=The+user+cancelled HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
                let mut answer = String::new();
                let _ = s.read_to_string(&mut answer);
            });
            true
        };
        let e = browser_grant(&authority, "c", "https://database.windows.net/.default", "", &open).err().unwrap();
        assert!(e.to_string().contains("access_denied") && e.to_string().contains("The user cancelled"), "{e}");
    }

    #[test]
    fn without_a_browser_the_error_points_to_the_other_methods() {
        let (authority, _server) = mock_token_endpoint(vec![]);
        let e = browser_grant(&authority, "c", "https://database.windows.net/.default", "", &|_| false).err().unwrap();
        assert!(e.to_string().contains("navegador"), "{e}");
    }

    #[test]
    fn the_password_grant_and_the_refresh_use_the_token_endpoint() {
        let (authority, server) = mock_token_endpoint(vec![
            r#"{"access_token":"AT2","refresh_token":"RT2","expires_in":3599}"#.to_string(),
            r#"{"error":"invalid_grant","error_description":"AADSTS50076: MFA\r\nTrace ID: x"}"#.to_string(),
        ]);
        let url = format!("{authority}/oauth2/v2.0/token");
        let v = post_form(&url, &[("grant_type", "password"), ("username", "ana@contoso.com"), ("password", "p&ss w=rd")]).unwrap();
        assert_eq!(grant_from(&v).unwrap().access, "AT2");
        let v = post_form(&url, &[("grant_type", "refresh_token")]).unwrap();
        assert!(grant_from(&v).err().unwrap().to_string().contains("AADSTS50076"));
        let requests = server.join().unwrap();
        let form = parse_query(requests[0].split_once("\r\n\r\n").unwrap().1);
        assert_eq!(form["password"], "p&ss w=rd", "the form is encoded and decodes back to what was typed");
        assert_eq!(form["username"], "ana@contoso.com");
    }
}
