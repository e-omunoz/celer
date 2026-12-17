//! Integration tests against real SQL Server and Informix servers (run in CI by .github/workflows/engines.yml).
//!   CELER_MSSQL_TEST="host=localhost port=1433 user=sa password=…"
//!   CELER_INFORMIX_TEST="host=localhost port=9089 user=informix password=in4mix database=celer" + CELER_IBM_LIB
//!   CELER_INFORMIX_JDBC_TEST="host=localhost port=9088 user=informix password=in4mix database=celer server=informix"
//!     + CELER_JAVA (java executable) + CELER_JDBC_JARS (the driver jar and bson, as a PATH-style list)
//! Informix runs the same suite over DRDA (IBM CLI) and over JDBC (Celer's bridge), and `informix_speed` reads
//! 200,000 rows through both.
//! Besides the driver itself (paging, types, transactions, cancel, metadata, startup script, plans), they run the
//! exact SQL the interface writes for each engine, produced by dev/engine-sql.ts from the tables as the driver
//! sees them: table filters, saved edits, generated scripts, UPSERT/MERGE, the FK lookup, the activity monitor
//! and the schema and data synchronization scripts.
//! The `library_*` tests run one saved library script (dev/library-sql.ts) on every engine: PostgreSQL
//! (CELER_PG_TEST), MySQL and MariaDB (CELER_MYSQL_TEST), SQL Server, Informix over DRDA and JDBC, SQLite in memory
//! and generic ODBC (CELER_ODBC_TEST, an ODBC connection string).

use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::json;

use crate::model::{Cell, ColKind, ConnConfig, DbKind, ObjectRef, ResultSet};
use crate::session::Driver;

fn spec(var: &str) -> Option<Vec<(String, String)>> {
    let s = std::env::var(var).ok()?;
    Some(s.split_whitespace().filter_map(|p| p.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect())
}

fn get(spec: &[(String, String)], key: &str) -> String {
    spec.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()).unwrap_or_default()
}

fn txt(c: &Cell) -> String {
    match c {
        Cell::Null => "NULL".into(),
        Cell::Bool(b) => b.to_string(),
        Cell::Int(i) => i.to_string(),
        Cell::Num(f) => f.to_string(),
        Cell::Text(s) => s.clone(),
    }
}

/// Every row of the first result (paging through the cursor).
fn all_rows(d: &mut dyn Driver, sql: &str) -> (Vec<crate::model::ColumnInfo>, Vec<Vec<Cell>>) {
    let out = d.execute(sql, 5000).unwrap_or_else(|e| panic!("{sql}\n→ {e}"));
    let first = out.results.into_iter().find(|r| !r.columns.is_empty()).unwrap_or_else(|| panic!("{sql}\n→ no result set"));
    let mut rows = first.rows;
    let mut more = first.has_more;
    while more {
        let f = d.fetch(5000).unwrap();
        rows.extend(f.rows);
        more = f.has_more;
    }
    (first.columns, rows)
}

fn scalar(d: &mut dyn Driver, sql: &str) -> String {
    let (_, rows) = all_rows(d, sql);
    txt(&rows[0][0])
}

/// A session closed with its manual transaction still open (a console closed, Celer quitting) never commits it: the
/// other session `d` still counts the rows `change` touched. Rollback and Cancelar in the interface end the same way.
pub(crate) fn assert_close_never_commits(d: &mut dyn Driver, mut other: Box<dyn Driver>, change: &str, count: &str) {
    let before = scalar(d, count);
    other.set_autocommit(false).unwrap();
    let out = other.execute(change, 10).unwrap_or_else(|e| panic!("{change}\n→ {e}"));
    assert!(out.in_transaction, "manual mode: {change} leaves a transaction open");
    drop(other);
    // The server may still hold the rows' locks for a moment (Informix does not wait for them: error -244).
    let mut last = String::new();
    for _ in 0..50 {
        match d.execute(count, 10) {
            Ok(out) => {
                let after = txt(&out.results[0].rows[0][0]);
                assert_eq!(after, before, "closing a session with an open transaction must not commit it");
                return;
            }
            Err(e) => last = e.to_string(),
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("{count}\n→ {last}");
}

#[derive(Deserialize)]
struct Statement {
    name: String,
    sql: String,
    rows: Option<usize>,
}

/// The statements the interface would write (dev/engine-sql.ts), for this shape of the test tables.
fn generated(shape: serde_json::Value) -> Vec<Statement> {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../dev/engine-sql.ts");
    let node = std::env::var("CELER_NODE").unwrap_or_else(|_| "node".into());
    let mut child = Command::new(node)
        .args(["--experimental-strip-types", "--no-warnings", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node (CELER_NODE) para dev/engine-sql.ts");
    child.stdin.take().unwrap().write_all(shape.to_string().as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "engine-sql.ts: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Runs the generated statements like the interface does (changes in one transaction) and checks their rows.
fn run_generated(d: &mut dyn Driver, statements: &[Statement]) {
    let mut failures = Vec::new();
    for st in statements {
        if st.sql.trim().is_empty() {
            continue;
        }
        let result = if st.name == "table changes" {
            // saveTable: manual mode, the whole batch, commit (rollback on error).
            d.close_cursor().ok();
            d.set_autocommit(false).unwrap();
            let r = d.execute(&st.sql, 1).and_then(|o| d.commit().map(|_| o));
            if r.is_err() {
                d.rollback().ok();
            }
            d.set_autocommit(true).unwrap();
            r.map(|_| None)
        } else {
            d.execute(&st.sql, 10_000).map(|out| {
                let rs = out.results.into_iter().find(|r| !r.columns.is_empty());
                rs.map(|r| {
                    let mut n = r.rows.len();
                    let mut more = r.has_more;
                    while more {
                        let f = d.fetch(10_000).unwrap();
                        n += f.rows.len();
                        more = f.has_more;
                    }
                    n
                })
            })
        };
        match (result, st.rows) {
            (Err(e), _) => failures.push(format!("✗ {}: {e}\n    {}", st.name, st.sql.replace('\n', "\n    "))),
            (Ok(Some(n)), Some(want)) if n != want => failures.push(format!("✗ {}: {n} filas, se esperaban {want}\n    {}", st.name, st.sql)),
            (Ok(None), Some(want)) => failures.push(format!("✗ {}: sin resultado, se esperaban {want} filas\n    {}", st.name, st.sql)),
            _ => println!("✓ {}", st.name),
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// The seed table as the driver reports it (columns, quoting, rows), for dev/engine-sql.ts.
fn table_shape(d: &mut dyn Driver, obj: &ObjectRef) -> serde_json::Value {
    let columns = d.table_columns(obj).unwrap();
    let quoted: Vec<String> = columns.iter().map(|c| d.quote_ident(&c.name)).collect();
    let qualified = d.qualified_name(obj);
    let (_, rows) = all_rows(d, &format!("SELECT * FROM {qualified} ORDER BY 1"));
    json!({ "qualified": qualified, "columns": columns, "quoted": quoted, "rows": rows })
}

fn result_set(d: &mut dyn Driver, sql: &str) -> ResultSet {
    let (columns, rows) = all_rows(d, sql);
    ResultSet { columns, rows, has_more: false, rows_affected: None }
}

/// A test that hangs fails instead: after `secs` it prints the JDBC bridge's threads (if it runs) and ends the process.
struct Watchdog(Option<std::sync::mpsc::Sender<()>>);

/// Where a test leaves a file for the engines workflow to collect: `CELER_ENGINE_OUT` (the workflow sets it), else the
/// system's temp folder, never the checkout.
fn engine_out(name: &str) -> std::path::PathBuf {
    std::env::var_os("CELER_ENGINE_OUT").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join(name)
}

fn watchdog(what: &'static str, secs: u64) -> Watchdog {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(Duration::from_secs(secs)) {
            eprintln!("\n✗ {what}: sin respuesta en {secs} s");
            dump_bridge_threads();
            std::process::abort();
        }
    });
    Watchdog(Some(tx))
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(());
        }
    }
}

/// `jcmd <pid> Thread.print` on the bridge's JVM, with the JDK of CELER_JAVA.
fn dump_bridge_threads() {
    let (Some(pid), Ok(java)) = (crate::jdbc::bridge_pid(), std::env::var("CELER_JAVA")) else { return };
    let jcmd = std::path::Path::new(&java).with_file_name(if cfg!(windows) { "jcmd.exe" } else { "jcmd" });
    eprintln!("Hilos de la JVM del puente ({pid}):");
    let _ = Command::new(jcmd).args([pid.to_string().as_str(), "Thread.print"]).status();
}

fn assert_cancel(d: &mut dyn Driver, slow_sql: &str) {
    let _guard = watchdog("cancelar una consulta", 120);
    let cancel = d.canceller();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(800));
        cancel();
    });
    let t0 = Instant::now();
    let r = d.execute(slow_sql, 10);
    t.join().unwrap();
    println!("cancelar: la consulta paró {:?} después de cancelarla → {}", t0.elapsed().saturating_sub(Duration::from_millis(800)), r.as_ref().err().map(|e| e.to_string()).unwrap_or_default().replace('\n', " · "));
    assert!(r.is_err(), "la consulta lenta debía cancelarse");
    assert!(t0.elapsed() < Duration::from_secs(15), "cancelar tardó {:?}", t0.elapsed());
    // The session is usable again.
    assert_eq!(scalar(d, "SELECT 1 FROM (SELECT 1 AS x) q").trim(), "1");
}

/// Ajustes › Ejecución › tiempo máximo: the core's deadline (session::with_deadline) stops a slow statement through the
/// driver's canceller, says so in its error, and the session answers again.
fn assert_timeout(d: &mut dyn Driver, slow_sql: &str) {
    let _guard = watchdog("tiempo máximo de una consulta", 120);
    let t0 = Instant::now();
    let cancel = d.canceller();
    let r = crate::session::with_deadline(cancel, 2, || d.execute(slow_sql, 10));
    println!("tiempo máximo: paró a los {:?} → {}", t0.elapsed(), r.as_ref().err().cloned().unwrap_or_default());
    assert_eq!(r.err().as_deref(), Some(crate::session::timeout_error(2).as_str()), "la consulta lenta debía pararse por tiempo");
    assert!(t0.elapsed() >= Duration::from_secs(2), "paró antes de tiempo: {:?}", t0.elapsed());
    assert!(t0.elapsed() < Duration::from_secs(17), "el tiempo máximo tardó {:?}", t0.elapsed());
    assert_eq!(scalar(d, "SELECT 1 FROM (SELECT 1 AS x) q").trim(), "1");
}

// ───────────────────────────────────────────────────────────────── SQL Server

fn mssql_cfg(database: &str) -> Option<ConnConfig> {
    let s = spec("CELER_MSSQL_TEST")?;
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Mssql;
    cfg.host = get(&s, "host");
    cfg.port = get(&s, "port").parse().ok();
    cfg.user = get(&s, "user");
    cfg.password = Some(get(&s, "password"));
    cfg.database = database.into();
    cfg.trust_cert = true;
    Some(cfg)
}

fn mssql(database: &str) -> Option<crate::mssql::MssqlDriver> {
    Some(crate::mssql::MssqlDriver::connect(mssql_cfg(database)?).expect("conexión SQL Server"))
}

const MSSQL_SEED: &str = "IF OBJECT_ID('dbo.celer_t') IS NOT NULL DROP TABLE dbo.celer_t;
IF OBJECT_ID('dbo.celer_p') IS NOT NULL DROP TABLE dbo.celer_p;
CREATE TABLE dbo.celer_p (id int PRIMARY KEY, nombre nvarchar(50) NOT NULL);
INSERT INTO dbo.celer_p VALUES (1, N'Uno'), (2, N'Dos');
CREATE TABLE dbo.celer_t (id int PRIMARY KEY, nombre nvarchar(100) NOT NULL, activo bit NULL, alta date NULL,
  importe decimal(12,2) NULL, notas nvarchar(max) NULL, parent_id int NULL REFERENCES dbo.celer_p(id), momento datetime NULL);
INSERT INTO dbo.celer_t VALUES
  (1, N'Ana Ruiz', 1, '2024-01-15', 120.50, N'nota 50% off', 1, '2024-01-15 10:30:00.003'),
  (2, N'Luis Peña', 0, '2024-02-20', 0.00, NULL, 2, NULL),
  (3, N'Zoë Martín', 1, NULL, -5.25, N'[corchetes]', NULL, NULL),
  (4, N'O''Neil', NULL, '2023-12-31', 99999.99, N'', 1, NULL);";

/// Generic ODBC (the driver manager of the system): a session closed with its manual transaction open is rolled back
/// first, never committed. CELER_ODBC_TEST is a connection string to a scratch database (for example the PostgreSQL
/// ODBC driver on the WSL engine: "DRIVER={PostgreSQL Unicode};SERVER=localhost;PORT=15432;DATABASE=celer;UID=celer;PWD=celer").
#[test]
fn odbc_close_never_commits() {
    let Ok(conn_str) = std::env::var("CELER_ODBC_TEST") else { return };
    let open = || {
        let cfg = ConnConfig { kind: DbKind::Odbc, odbc_conn_str: conn_str.clone(), ..Default::default() };
        Box::new(crate::odbc_driver::OdbcDriver::connect(cfg, crate::odbc::system_manager().to_string()).unwrap()) as Box<dyn Driver>
    };
    let mut d = open();
    let d: &mut dyn Driver = d.as_mut();
    let _ = d.execute("DROP TABLE odbc_tx_close", 10);
    d.execute("CREATE TABLE odbc_tx_close (id INT)", 10).unwrap();
    d.execute("INSERT INTO odbc_tx_close VALUES (1)", 10).unwrap();
    d.execute("INSERT INTO odbc_tx_close VALUES (2)", 10).unwrap();
    assert_close_never_commits(d, open(), "DELETE FROM odbc_tx_close WHERE id > 1", "SELECT COUNT(*) FROM odbc_tx_close");
    assert_close_never_commits(d, open(), "INSERT INTO odbc_tx_close VALUES (3)", "SELECT COUNT(*) FROM odbc_tx_close");
    d.execute("DROP TABLE odbc_tx_close", 10).unwrap();
}

#[test]
fn mssql_engine() {
    let Some(mut master) = mssql("master") else { return };
    master.execute("IF DB_ID('celer_test') IS NULL CREATE DATABASE celer_test", 10).unwrap();
    drop(master);
    let mut d = mssql("celer_test").unwrap();
    let d: &mut dyn Driver = &mut d;
    assert_eq!(d.current_database().unwrap(), "celer_test");
    assert!(d.server_info().unwrap().contains("SQL Server"), "{}", d.server_info().unwrap());
    d.execute(MSSQL_SEED, 10).unwrap();

    // Types as the grid gets them.
    let (cols, rows) = all_rows(d, "SELECT * FROM dbo.celer_t ORDER BY id");
    assert_eq!(rows.len(), 4);
    let kinds: Vec<ColKind> = cols.iter().map(|c| c.kind).collect();
    assert_eq!(kinds, vec![ColKind::Number, ColKind::Text, ColKind::Bool, ColKind::Date, ColKind::Number, ColKind::Text, ColKind::Number, ColKind::Date]);
    assert!(matches!(rows[0][2], Cell::Bool(true)));
    assert_eq!(txt(&rows[0][3]), "2024-01-15");
    assert_eq!(txt(&rows[0][4]), "120.50");
    assert_eq!(txt(&rows[2][1]), "Zoë Martín");

    // Metadata: databases, schemas, tables, the FK as the interface parses it, columns, DDL, completion.
    let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(d.children(&[]).unwrap().iter().any(|n| n.name == "celer_test"));
    assert!(d.databases().unwrap().contains(&"celer_test".to_string()));
    let schemas = d.children(&p(&["celer_test"])).unwrap();
    assert!(schemas.iter().any(|n| n.name == "dbo" && n.kind == "schema"), "{:?}", schemas.iter().map(|n| (&n.name, &n.kind)).collect::<Vec<_>>());
    let folders = d.children(&p(&["celer_test", "dbo"])).unwrap();
    let tables_folder = folders.iter().find(|n| n.kind == "folder" && n.path.last().map(String::as_str) == Some("tables")).expect("carpeta de tablas");
    let tables = d.children(&tables_folder.path).unwrap();
    let t_node = tables.iter().find(|n| n.name == "celer_t").expect("celer_t");
    let obj = t_node.obj.clone().unwrap();
    assert_eq!(obj.kind, "table");
    let fks = d.children(&[t_node.path.clone(), vec!["fks".into()]].concat()).unwrap();
    let fk = fks.iter().find(|n| n.kind == "key").expect("la clave foránea");
    let fk_re = regex_lite(fk.detail.as_deref().unwrap_or(""));
    assert!(fk_re, "detalle de FK con otro formato: {:?}", fk.detail);
    assert_eq!(fk.obj.as_ref().unwrap().name, "celer_p");
    let columns = d.table_columns(&obj).unwrap();
    assert!(columns[0].primary_key && !columns[0].nullable);
    assert!(d.ddl(&obj).unwrap().to_uppercase().contains("CREATE TABLE"));
    assert!(d.completion("celer_test").unwrap().tables.iter().any(|t| t.name == "celer_t"));
    // Key and index columns joined in the driver (no FOR XML PATH): order, brackets and DESC as SQL Server has them.
    assert!(!d.server_info().unwrap().contains("Synapse"));
    d.execute("CREATE INDEX ix_celer_t_alta ON dbo.celer_t (alta DESC, nombre); CREATE UNIQUE INDEX [ux_celer_t_mom]]] ON dbo.celer_t (momento, id)", 10).unwrap();
    let ddl = d.ddl(&obj).unwrap();
    assert!(ddl.contains("    [id] int NOT NULL,"), "{ddl}");
    assert!(ddl.contains("] PRIMARY KEY CLUSTERED ([id])"), "{ddl}");
    assert!(ddl.contains(" FOREIGN KEY ([parent_id]) REFERENCES [dbo].[celer_p] ([id])"), "{ddl}");
    assert!(ddl.contains("\nCREATE NONCLUSTERED INDEX [ix_celer_t_alta] ON [celer_test].[dbo].[celer_t] ([alta] DESC, [nombre]);"), "{ddl}");
    assert!(ddl.contains("\nCREATE UNIQUE NONCLUSTERED INDEX [ux_celer_t_mom]]] ON [celer_test].[dbo].[celer_t] ([momento], [id]);"), "{ddl}");
    let indexes = d.children(&[t_node.path.clone(), vec!["indexes".into()]].concat()).unwrap();
    let ix = indexes.iter().find(|n| n.name == "ix_celer_t_alta").expect("ix_celer_t_alta");
    assert_eq!(ix.detail.as_deref(), Some("(alta, nombre) · nonclustered"));
    assert!(indexes.iter().any(|n| n.detail.as_deref() == Some("(id) · PK · clustered")), "{:?}", indexes.iter().map(|n| &n.detail).collect::<Vec<_>>());
    assert_eq!(fk.detail.as_deref(), Some("parent_id → dbo.celer_p(id)"));
    // Identity seed, CHECK, PERSISTED, INCLUDE, filters and other kinds of index, as SQL Server has them.
    d.execute("IF OBJECT_ID('dbo.ddl_f') IS NOT NULL DROP TABLE dbo.ddl_f;
               CREATE TABLE dbo.ddl_f (id int IDENTITY(1000,5) PRIMARY KEY, q int CONSTRAINT ck_ddl_f_q CHECK (q > 0), s nvarchar(10), doble AS (q * 2) PERSISTED, doc xml, g geometry);
               CREATE INDEX ix_ddl_f ON dbo.ddl_f (q) INCLUDE (s) WHERE q > 10;
               CREATE PRIMARY XML INDEX px_ddl_f ON dbo.ddl_f (doc);
               CREATE XML INDEX sx_ddl_f ON dbo.ddl_f (doc) USING XML INDEX px_ddl_f FOR PATH;
               CREATE SPATIAL INDEX gx_ddl_f ON dbo.ddl_f (g) WITH (BOUNDING_BOX = (0, 0, 100, 100));", 10).unwrap();
    let f_obj = ObjectRef { database: "celer_test".into(), schema: "dbo".into(), name: "ddl_f".into(), kind: "table".into() };
    let ddl = d.ddl(&f_obj).unwrap();
    for want in [
        "[id] int IDENTITY(1000,5) NOT NULL",
        "[doble] AS ([q]*(2)) PERSISTED",
        "CONSTRAINT [ck_ddl_f_q] CHECK ([q]>(0))",
        "CREATE NONCLUSTERED INDEX [ix_ddl_f] ON [celer_test].[dbo].[ddl_f] ([q]) INCLUDE ([s]) WHERE ([q]>(10));",
        "CREATE PRIMARY XML INDEX [px_ddl_f] ON [celer_test].[dbo].[ddl_f] ([doc]);",
        "CREATE XML INDEX [sx_ddl_f] ON [celer_test].[dbo].[ddl_f] ([doc]) USING XML INDEX [px_ddl_f] FOR PATH;",
        "CREATE SPATIAL INDEX [gx_ddl_f] ON [celer_test].[dbo].[ddl_f] ([g]) USING GEOMETRY_",
        " WITH (BOUNDING_BOX = (0, 0, 100, 100));",
    ] {
        assert!(ddl.contains(want), "{want}\n{ddl}");
    }
    d.execute("IF OBJECT_ID('dbo.ddl_c') IS NOT NULL DROP TABLE dbo.ddl_c; CREATE TABLE dbo.ddl_c (a int, b int); CREATE NONCLUSTERED COLUMNSTORE INDEX cs_ddl_c ON dbo.ddl_c (b, a)", 10).unwrap();
    let c_ddl = d.ddl(&ObjectRef { database: "celer_test".into(), schema: "dbo".into(), name: "ddl_c".into(), kind: "table".into() }).unwrap();
    assert!(c_ddl.contains("CREATE NONCLUSTERED COLUMNSTORE INDEX [cs_ddl_c] ON [celer_test].[dbo].[ddl_c] ("), "{c_ddl}");
    // It runs back as it is (under another name, GO-free since every index is its own statement).
    let copy = ddl.replace("ddl_f", "ddl_f2").replace("[PK__", "[PK2__");
    d.execute("IF OBJECT_ID('dbo.ddl_f2') IS NOT NULL DROP TABLE dbo.ddl_f2", 10).unwrap();
    d.execute(&copy, 10).unwrap_or_else(|e| panic!("{e}\n{copy}"));

    // Paging through a cursor, closing it half way.
    d.execute("IF OBJECT_ID('dbo.many') IS NOT NULL DROP TABLE dbo.many; SELECT TOP 3000 ROW_NUMBER() OVER (ORDER BY (SELECT NULL)) AS n INTO dbo.many FROM sys.all_objects a CROSS JOIN sys.all_objects b", 10).unwrap();
    let out = d.execute("SELECT n FROM dbo.many ORDER BY n", 1000).unwrap();
    assert!(out.results[0].has_more && out.results[0].rows.len() == 1000);
    let f = d.fetch(1500).unwrap();
    assert_eq!(f.rows.len(), 1500);
    d.close_cursor().unwrap();
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM dbo.many"), "3000");

    // Transactions (manual mode) and their state.
    d.set_autocommit(false).unwrap();
    let out = d.execute("UPDATE dbo.many SET n = n WHERE n = 1", 10).unwrap();
    assert!(out.in_transaction);
    assert!(!d.rollback().unwrap());
    d.execute("DELETE FROM dbo.many WHERE n > 2990", 10).unwrap();
    d.commit().unwrap();
    d.set_autocommit(true).unwrap();
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM dbo.many"), "2990");
    assert_close_never_commits(d, Box::new(mssql("celer_test").unwrap()), "DELETE FROM dbo.many WHERE n > 2980", "SELECT COUNT(*) FROM dbo.many");

    // Errors with SQL Server's own message.
    let err = d.execute("SELECT nope FROM dbo.celer_t", 10).unwrap_err().to_string();
    assert!(err.contains("Msg 207"), "{err}");

    // PRINT and RAISERROR below severity 11 reach the Output area (the patched tiberius, #67); 11 and above fail.
    let out = d.execute("PRINT 'hola'; SELECT 1 AS uno", 10).unwrap();
    assert!(out.messages.iter().any(|m| m == "hola"), "{:?}", out.messages);
    assert_eq!(out.results.len(), 1);
    assert_eq!(txt(&out.results[0].rows[0][0]), "1");
    let out = d.execute("PRINT 'solo un mensaje'", 10).unwrap();
    assert!(out.results.is_empty() && out.messages.iter().any(|m| m == "solo un mensaje"), "{:?}", out.messages);
    d.execute("CREATE OR ALTER PROCEDURE dbo.celer_progreso AS BEGIN RAISERROR('progreso', 0, 1) WITH NOWAIT; SELECT 2 AS dos; PRINT 'fin del procedimiento'; END", 10).unwrap();
    let out = d.execute("EXEC dbo.celer_progreso", 10).unwrap();
    assert!(out.messages.iter().any(|m| m == "Msg 50000, nivel 0: progreso"), "{:?}", out.messages);
    assert!(out.messages.iter().any(|m| m == "fin del procedimiento"), "{:?}", out.messages);
    assert_eq!(txt(&out.results[0].rows[0][0]), "2");
    let err = d.execute("RAISERROR('fallo', 16, 1)", 10).unwrap_err().to_string();
    assert!(err.contains("fallo") && err.contains("Msg 50000"), "{err}");
    // USE's "Changed database context" is left out: it only echoes the USE.
    let out = d.execute("USE celer_test; SELECT MAX(alta) FROM dbo.celer_t", 10).unwrap();
    assert!(!out.messages.iter().any(|m| m.contains("5701") || m.contains("database context")), "{:?}", out.messages);
    // A single INSERT goes as DML (a row count): a trigger's PRINT is still told.
    d.execute("IF OBJECT_ID('dbo.celer_msg') IS NOT NULL DROP TABLE dbo.celer_msg; CREATE TABLE dbo.celer_msg (a int)", 10).unwrap();
    d.execute("CREATE TRIGGER dbo.celer_msg_ins ON dbo.celer_msg AFTER INSERT AS PRINT 'fila insertada'", 10).unwrap();
    let out = d.execute("INSERT INTO dbo.celer_msg VALUES (1)", 10).unwrap();
    assert!(out.messages.iter().any(|m| m == "fila insertada"), "{:?}", out.messages);
    assert_eq!(out.results[0].rows_affected, Some(1));
    // When the statement fails, what the trigger printed before its RAISERROR comes first, as in SSMS (#159).
    d.execute("CREATE OR ALTER TRIGGER dbo.celer_msg_chk ON dbo.celer_msg AFTER INSERT, UPDATE, DELETE AS BEGIN PRINT 'hola'; IF EXISTS (SELECT 1 FROM inserted WHERE a < 0) OR EXISTS (SELECT 1 FROM deleted WHERE a < 0) RAISERROR('negativo', 16, 1) END", 10).unwrap();
    let out = d.execute("UPDATE dbo.celer_msg SET a = a", 10).unwrap();
    assert!(out.messages.iter().any(|m| m == "hola"), "{:?}", out.messages);
    for dml in ["INSERT INTO dbo.celer_msg VALUES (-1)", "UPDATE dbo.celer_msg SET a = -a WHERE a = 1", "DELETE FROM dbo.celer_msg WHERE a < 0", "MERGE dbo.celer_msg AS t USING (SELECT -2 AS a) s ON t.a = s.a WHEN NOT MATCHED THEN INSERT (a) VALUES (s.a);"] {
        let err = d.execute(dml, 10).map(|o| format!("{o:?}")).expect_err(dml).to_string();
        let hola = err.find("hola").unwrap_or_else(|| panic!("{dml}: the PRINT before the error was lost: {err}"));
        assert!(err.find("negativo").is_some_and(|at| at > hola), "{dml}: {err}");
    }
    d.execute("DROP TRIGGER dbo.celer_msg_chk; DELETE FROM dbo.celer_msg; INSERT INTO dbo.celer_msg VALUES (1)", 10).unwrap();
    // A PRINT after a result read in pages comes with the page that reaches it.
    let out = d.execute("SELECT TOP 50 a.object_id FROM sys.all_objects a; PRINT 'tras el resultado'", 10).unwrap();
    assert!(out.results[0].has_more);
    let mut later = Vec::new();
    loop {
        let f = d.fetch(10).unwrap();
        later.extend(f.messages);
        if !f.has_more {
            break;
        }
    }
    assert!(later.iter().any(|m| m == "tras el resultado"), "{later:?}");
    d.execute("DROP TABLE dbo.celer_msg; DROP PROCEDURE dbo.celer_progreso", 10).unwrap();

    // Dates: what the grid shows must be accepted back as it is (datetime is .003 precision).
    d.execute("IF OBJECT_ID('dbo.dt') IS NOT NULL DROP TABLE dbo.dt; CREATE TABLE dbo.dt (id int PRIMARY KEY, a datetime, b datetime2(7), c time(7), e smalldatetime, f datetimeoffset(7), g date);
               INSERT INTO dbo.dt VALUES (1, '2024-03-15 10:20:30.003', '2024-03-15 10:20:30.1234567', '08:30:00.5', '2024-03-15 10:20', '2024-03-15 10:20:30.25 +02:00', '2024-03-15'),
                                         (2, '2024-03-15 23:59:59.997', '2024-03-15 00:00:00', '00:00:00', '2024-03-15 00:00', '2024-03-15 00:00:00 -05:00', '2024-12-31')", 10).unwrap();
    let (_, dt) = all_rows(d, "SELECT a, b, c, e, f, g FROM dbo.dt ORDER BY id");
    assert_eq!(txt(&dt[0][0]), "2024-03-15 10:20:30.003");
    assert_eq!(txt(&dt[0][1]), "2024-03-15 10:20:30.1234567");
    assert_eq!(txt(&dt[0][2]), "08:30:00.5");
    for (i, col) in ["a", "b", "c", "e", "f", "g"].iter().enumerate() {
        for row in &dt {
            let shown = txt(&row[i]);
            let n = scalar(d, &format!("SELECT COUNT(*) FROM dbo.dt WHERE {col} = N'{shown}'"));
            assert_eq!(n, "1", "{col} = '{shown}' no encuentra su fila");
            d.execute(&format!("UPDATE dbo.dt SET {col} = N'{shown}' WHERE {col} = N'{shown}'"), 10).unwrap_or_else(|e| panic!("{col} = '{shown}': {e}"));
        }
    }

    // money / smallmoney: exact, with their 4 decimals.
    let (_, m) = all_rows(d, "SELECT CAST(123456789012.3456 AS money), CAST(12.5 AS money), CAST(-214748.3648 AS smallmoney), CAST(NULL AS money)");
    assert_eq!(m[0].iter().map(txt).collect::<Vec<_>>(), vec!["123456789012.3456", "12.5000", "-214748.3648", "NULL"]);

    // Unicode through N'' literals (as the interface writes them).
    d.execute("IF OBJECT_ID('dbo.uni') IS NOT NULL DROP TABLE dbo.uni; CREATE TABLE dbo.uni (id int PRIMARY KEY, s nvarchar(50), v varchar(50))", 10).unwrap();
    d.execute("INSERT INTO dbo.uni VALUES (1, N'😀 李 ñ ж', N'ñandú')", 10).unwrap();
    assert_eq!(scalar(d, "SELECT s FROM dbo.uni"), "😀 李 ñ ж");
    assert_eq!(scalar(d, "SELECT v FROM dbo.uni"), "ñandú");

    // Execution plans: SHOWPLAN_XML on a SELECT and on an UPDATE (which then must not run), and off again.
    d.execute("SET SHOWPLAN_XML ON", 1).unwrap();
    for (name, sql) in [("select", "SELECT t.nombre, p.nombre FROM dbo.celer_t t JOIN dbo.celer_p p ON p.id = t.parent_id WHERE t.importe > 10"), ("update", "UPDATE dbo.celer_t SET importe = importe + 1 WHERE id = 1")] {
        let out = d.execute(sql, 10).unwrap();
        let xml = out.results.iter().find(|r| !r.columns.is_empty()).map(|r| txt(&r.rows[0][0])).unwrap_or_default();
        assert!(xml.contains("<ShowPlanXML") && xml.contains("<QueryPlan"), "{name}: {xml:.200}");
        let _ = std::fs::write(engine_out(&format!("target-showplan-{name}.xml")), &xml);
    }
    d.execute("SET SHOWPLAN_XML OFF", 1).unwrap();
    assert_eq!(scalar(d, "SELECT importe FROM dbo.celer_t WHERE id = 1"), "120.50", "el UPDATE bajo SHOWPLAN no debe ejecutarse");
    let out = d.execute("UPDATE dbo.celer_t SET importe = importe WHERE id = 1", 10).unwrap();
    assert_eq!(out.results.iter().find_map(|r| r.rows_affected), Some(1));
    // A DML batch with a later SELECT and no ';' keeps the SELECT's grid.
    let out = d.execute("UPDATE dbo.many SET n = n WHERE n = 1\nSELECT n FROM dbo.many WHERE n <= 5", 100).unwrap();
    assert!(out.results.iter().any(|r| r.columns.len() == 1 && r.rows.len() == 5), "{:?}", out.results);
    // GO batches, as SSMS writes them: CREATE VIEW must start its own batch; GO n repeats one.
    d.execute("IF OBJECT_ID('dbo.go_v') IS NOT NULL DROP VIEW dbo.go_v\nGO\nIF OBJECT_ID('dbo.go_a') IS NOT NULL DROP TABLE dbo.go_a\nCREATE TABLE dbo.go_a (id int IDENTITY)\nGO\nCREATE VIEW dbo.go_v AS SELECT id FROM dbo.go_a\nGO\nINSERT dbo.go_a DEFAULT VALUES\nGO 3\n", 10).unwrap();
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM dbo.go_v"), "3");
    let err = d.execute("SELECT 1\nGO\nSELECT nope FROM dbo.go_a\nGO\nINSERT dbo.go_a DEFAULT VALUES", 10).unwrap_err().to_string();
    assert!(err.starts_with("Lote 2 de 3:"), "{err}");
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM dbo.go_a"), "3", "the batches after an error are not sent");
    // Batches behind a paged result: sent once it is read, or told as dropped.
    let out = d.execute("SELECT n FROM dbo.many\nGO\nINSERT dbo.go_a DEFAULT VALUES\nGO\nSELECT 7", 100).unwrap();
    assert!(out.messages.iter().any(|m| m.starts_with("Quedan 2 lotes")), "{:?}", out.messages);
    let f = d.fetch(5000).unwrap();
    assert!(!f.has_more && f.extra.iter().any(|r| r.rows.len() == 1 && txt(&r.rows[0][0]) == "7"), "{:?}", f.extra);
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM dbo.go_a"), "4");
    d.execute("SELECT n FROM dbo.many\nGO\nINSERT dbo.go_a DEFAULT VALUES", 100).unwrap();
    let out = d.execute("SELECT 1", 10).unwrap();
    assert!(out.messages.iter().any(|m| m.starts_with("No se ejecutó 1 lote")), "{:?}", out.messages);
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM dbo.go_a"), "4");

    // An error raised after a result's columns (a conversion failing on row n, divide by zero) fails the statement,
    // in the first page or a later one, in a later statement of the batch, and stops a GO script there (#129).
    let err = d.execute("SELECT CAST(v AS int) AS n FROM (VALUES('1'),('2'),('x'),('4')) t(v)", 100).unwrap_err().to_string();
    assert!(err.contains("Msg 245") && err.contains("tras leer 2 filas"), "{err}");
    let err = d.execute("SELECT CAST(v AS int) FROM (VALUES('1'),('x')) t(v)", 100).unwrap_err().to_string();
    assert!(err.contains("Msg 245"), "{err}");
    let err = d.execute("SELECT 1 AS a; SELECT 1/0 AS b", 100).unwrap_err().to_string();
    assert!(err.contains("Msg 8134") && err.contains("Se descartan los 2 resultados"), "{err}");
    let err = d.execute("PRINT 'antes'; SELECT 1/0 AS b", 100).unwrap_err().to_string();
    assert!(err.starts_with("antes\n") && err.contains("Msg 8134"), "{err}");
    let late = "SELECT CAST(CASE WHEN n = 3001 THEN 'x' ELSE CAST(n AS varchar(10)) END AS int) AS n FROM (SELECT TOP 4000 ROW_NUMBER() OVER (ORDER BY (SELECT NULL)) n FROM sys.all_objects a CROSS JOIN sys.all_objects b) s";
    let out = d.execute(late, 100).unwrap();
    assert!(out.results[0].has_more);
    let err = loop {
        match d.fetch(500) {
            Ok(f) => assert!(f.has_more, "the error of row 3001 was lost: {} rows", f.rows.len()),
            Err(e) => break e.to_string(),
        }
    };
    assert!(err.contains("Msg 245"), "{err}");
    assert_eq!(scalar(d, "SELECT 1"), "1");
    // A later statement fails while the first result is paged.
    let out = d.execute("SELECT TOP 50 a.object_id FROM sys.all_objects a; SELECT 1/0 AS b", 10).unwrap();
    assert!(out.results[0].has_more);
    let err = loop {
        match d.fetch(10) {
            Ok(f) => assert!(f.has_more, "the divide by zero after the paged result was lost"),
            Err(e) => break e.to_string(),
        }
    };
    assert!(err.contains("Msg 8134"), "{err}");
    let err = d.execute("SELECT CAST(v AS int) FROM (VALUES('1'),('x')) t(v)\nGO\nINSERT dbo.go_a DEFAULT VALUES", 10).unwrap_err().to_string();
    assert!(err.starts_with("Lote 1 de 2:") && err.contains("Msg 245"), "{err}");
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM dbo.go_a"), "4", "the batch after the failing one is not sent");
    let err = d.execute(&format!("{late}\nGO\nINSERT dbo.go_a DEFAULT VALUES"), 100).map(|_| loop {
        match d.fetch(1000) {
            Ok(f) if f.has_more => {}
            Ok(_) => break String::new(),
            Err(e) => break e.to_string(),
        }
    });
    let err = err.unwrap();
    assert!(err.contains("Msg 245") && err.contains("No se ejecutó 1 lote del script por este error"), "{err}");
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM dbo.go_a"), "4", "the batch after the failing one is not sent");
    let out = d.execute("SELECT 1", 10).unwrap();
    assert!(!out.messages.iter().any(|m| m.contains("lote")), "the stopped batch is not told as dropped: {:?}", out.messages);
    // Export fails and leaves no file, in the first page or a later one.
    let dir = std::env::temp_dir().join(format!("celer-mssql-export-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (sql, what) in [(late.to_string(), "later page"), (late.replace("3001", "30"), "first page")] {
        let path = dir.join("fallo.csv");
        let o = crate::export::ExportOptions { path: path.to_string_lossy().into(), ..Default::default() };
        let err = crate::export::export(d, &sql, &o, DbKind::Mssql, &|_| {}, &|| false).unwrap_err().to_string();
        assert!(err.contains("Msg 245"), "{what}: {err}");
        assert!(!path.exists() && !dir.join("fallo.csv.partial").exists(), "{what}: a file was left");
    }
    let _ = std::fs::remove_dir_all(&dir);

    // Cancel a running statement.
    let e = d.execute("SELECT * FROM celer_secret_42 WHERE x = 'celer-secret-42'", 10).expect_err("tabla inexistente").to_string();
    crate::errlog::assert_scrubbed("SQL Server", &e, "celer_secret_42");
    crate::assert_report_banner("SQL Server", &d.server_info().unwrap(), &["localhost", "1433", "celerdemo"]);
    assert_cancel(d, "WAITFOR DELAY '00:00:30'");
    assert_timeout(d, "WAITFOR DELAY '00:00:30'");

    // The SQL the interface writes, run for real.
    let dt_obj = ObjectRef { database: "celer_test".into(), schema: "dbo".into(), name: "dt".into(), kind: "table".into() };
    let mut shape = json!({ "kind": "mssql", "t": table_shape(d, &obj), "dt": table_shape(d, &dt_obj) });
    // Schema comparison: two schemas with known differences.
    // Drops in a batch of their own: SQL Server compiles a whole batch first, so an INSERT next to them would be
    // checked against a table of another shape left by an earlier run (Msg 213) before the DROP ran.
    d.execute("IF SCHEMA_ID('sc_a') IS NULL EXEC('CREATE SCHEMA sc_a'); IF SCHEMA_ID('sc_b') IS NULL EXEC('CREATE SCHEMA sc_b');
               IF OBJECT_ID('sc_a.cli') IS NOT NULL DROP TABLE sc_a.cli; IF OBJECT_ID('sc_b.cli') IS NOT NULL DROP TABLE sc_b.cli;
               IF OBJECT_ID('sc_a.fac') IS NOT NULL DROP TABLE sc_a.fac; IF OBJECT_ID('sc_b.fac') IS NOT NULL DROP TABLE sc_b.fac;
               IF OBJECT_ID('sc_b.old') IS NOT NULL DROP TABLE sc_b.old;", 10).unwrap();
    d.execute("CREATE TABLE sc_a.cli (id int NOT NULL PRIMARY KEY, nombre nvarchar(120) NOT NULL, email nvarchar(200) NULL, vip bit NULL);
               CREATE TABLE sc_a.fac (id int NOT NULL PRIMARY KEY, importe decimal(12,2) NOT NULL);
               CREATE TABLE sc_b.cli (id int NOT NULL PRIMARY KEY, nombre nvarchar(100) NOT NULL, email nvarchar(200) NOT NULL, legacy nvarchar(10) NULL);
               CREATE TABLE sc_b.old (id bigint NOT NULL PRIMARY KEY);
               INSERT INTO sc_b.cli VALUES (1, N'Ana', N'ana@x.es', N'L1');", 10).unwrap();
    shape["schemas"] = schema_shape(d, "celer_test", "sc_a", "sc_b");
    // Data comparison: same structure, different rows; the target has an identity key.
    d.execute("IF OBJECT_ID('dbo.dc_a') IS NOT NULL DROP TABLE dbo.dc_a; IF OBJECT_ID('dbo.dc_b') IS NOT NULL DROP TABLE dbo.dc_b;", 10).unwrap();
    d.execute("CREATE TABLE dbo.dc_a (id int NOT NULL PRIMARY KEY, nombre nvarchar(50), activo bit, alta datetime2(3), importe decimal(10,2));
               CREATE TABLE dbo.dc_b (id int IDENTITY(1,1) NOT NULL PRIMARY KEY, nombre nvarchar(50), activo bit, alta datetime2(3), importe decimal(10,2));
               INSERT INTO dbo.dc_a VALUES (1, N'Ana', 1, '2024-01-01 10:00:00.125', 1.50), (2, N'Luis', 0, NULL, NULL), (4, N'Zoë 李', NULL, '2024-12-31', -2.25);
               SET IDENTITY_INSERT dbo.dc_b ON; INSERT INTO dbo.dc_b (id, nombre, activo, alta, importe) VALUES (1, N'Ana', 1, '2024-01-01 10:00:00.125', 1.50), (2, N'Luís', 1, NULL, 3.00), (3, N'Viejo', 1, NULL, NULL); SET IDENTITY_INSERT dbo.dc_b OFF;", 10).unwrap();
    let dc_b = ObjectRef { database: "celer_test".into(), schema: "dbo".into(), name: "dc_b".into(), kind: "table".into() };
    shape["data"] = json!({
        "source": result_set(d, "SELECT * FROM dbo.dc_a ORDER BY id"),
        "target": result_set(d, "SELECT * FROM dbo.dc_b ORDER BY id"),
        "key": ["id"],
        "table": d.qualified_name(&dc_b),
        "targetColumns": d.table_columns(&dc_b).unwrap(),
    });
    let statements = generated(shape);
    run_generated(d, &statements);
    // After the scripts: the target schema has the source's columns, and dc_b the rows of dc_a (plus its own extra).
    let cols: Vec<String> = d.table_columns(&ObjectRef { database: "celer_test".into(), schema: "sc_b".into(), name: "cli".into(), kind: "table".into() }).unwrap().iter().map(|c| format!("{} {} {}", c.name, c.type_name, c.nullable)).collect();
    assert!(cols.iter().any(|c| c.starts_with("vip ")), "{cols:?}");
    assert!(cols.iter().any(|c| c.starts_with("nombre ") && c.contains("120")), "{cols:?}");
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM sc_b.fac"), "0");
    let (_, rows) = all_rows(d, "SELECT id, nombre, activo, importe FROM dbo.dc_b ORDER BY id");
    let got: Vec<String> = rows.iter().map(|r| r.iter().map(txt).collect::<Vec<_>>().join("|")).collect();
    assert_eq!(got, vec!["1|Ana|true|1.50", "2|Luis|false|NULL", "3|Viejo|true|NULL", "4|Zoë 李|NULL|-2.25"]);
    // The identity of dc_b goes on from there (IDENTITY_INSERT left off).
    d.execute("INSERT INTO dbo.dc_b (nombre) VALUES (N'siguiente')", 10).unwrap();

    // Startup script: run on connect; a broken one says so.
    let mut cfg = mssql_cfg("celer_test").unwrap();
    cfg.startup_sql = "SET LANGUAGE Spanish; SET DATEFORMAT ymd".into();
    let mut s = crate::mssql::MssqlDriver::connect(cfg.clone()).unwrap();
    assert_eq!(scalar(&mut s, "SELECT @@LANGUAGE"), "Español");
    cfg.startup_sql = "SELEC 1".into();
    let err = crate::mssql::MssqlDriver::connect(cfg).err().expect("script erróneo").to_string();
    assert!(err.contains("script de inicio"), "{err}");

    // Activity: ending another session.
    let mut other = mssql("celer_test").unwrap();
    let spid = scalar(&mut other, "SELECT @@SPID");
    d.execute(&format!("KILL {spid}"), 10).unwrap();
    // The killed session reconnects on its next statement (or reports the loss once).
    let again = other.execute("SELECT 1", 10).or_else(|_| other.execute("SELECT 1", 10));
    assert!(again.is_ok(), "{:?}", again.err());

    // USE moves the session; use_database too.
    d.execute("USE master", 10).unwrap();
    assert_eq!(d.current_database().unwrap(), "master");
    d.use_database("celer_test").unwrap();
    assert_eq!(scalar(d, "SELECT DB_NAME()"), "celer_test");
}

/// A big result left half read (a page of 500, as the interface asks for). Without session state, the next statement
/// goes on at once in the session's reserve connection; with a transaction or #temp tables, the session keeps its
/// connection (same SPID) and they survive.
#[test]
fn mssql_abandoned_cursor() {
    let Some(mut d) = mssql("tempdb") else { return };
    let d: &mut dyn Driver = &mut d;
    // 200.000 rows of ~200 bytes: far more than the network buffers hold, so the server is still sending.
    d.execute("IF OBJECT_ID('dbo.celer_big') IS NOT NULL DROP TABLE dbo.celer_big;
               SELECT TOP 200000 ROW_NUMBER() OVER (ORDER BY (SELECT NULL)) AS n, REPLICATE(N'x', 100) AS relleno
               INTO dbo.celer_big FROM sys.all_objects a CROSS JOIN sys.all_objects b", 10).unwrap();
    let page = |d: &mut dyn Driver| {
        let t0 = Instant::now();
        let out = d.execute("SELECT n, relleno FROM dbo.celer_big", 500).unwrap();
        assert!(out.results[0].has_more && out.results[0].rows.len() == 500);
        t0.elapsed().as_millis()
    };
    for round in 1..=3 {
        let first = page(d);
        let t0 = Instant::now();
        let out = d.execute("SELECT DB_NAME(), @@LANGUAGE", 10).unwrap();
        let next = t0.elapsed().as_millis();
        eprintln!("cursor abandonado sin estado, ronda {round}: primera página {first} ms, siguiente consulta {next} ms; {:?}", out.messages);
        // What is checked is that it went on in the reserve connection (the message), not reading the rest of the
        // result; the time bound is only a generous backstop, so a loaded machine does not fail it (#165).
        assert!(out.messages.iter().any(|m| m.contains("sigue en la conexión de reserva")), "{:?}", out.messages);
        assert!(next < 3000, "la consulta tras el cursor abandonado tardó {next} ms");
        // Same database (and startup script) on the reserve.
        assert_eq!(txt(&out.results[0].rows[0][0]), "tempdb");
        // How the old connection was cut and closed, in the background, comes with the next statement.
        let later = d.execute("SELECT 1", 10).unwrap();
        eprintln!("  después: {:?}", later.messages);
    }
    // "Pedir más" still works after a cut: a new cursor pages on.
    page(d);
    assert_eq!(d.fetch(500).unwrap().rows.len(), 500);
    // Metadata on the session closes that result: the next fetch says so instead of ending it short (#131).
    let obj = ObjectRef { database: "tempdb".into(), schema: "dbo".into(), name: "celer_big".into(), kind: "table".into() };
    assert_eq!(d.table_columns(&obj).unwrap().len(), 2);
    let err = d.fetch(500).expect_err("fetch tras cerrarse el resultado");
    assert_eq!(err.to_string(), crate::session::CURSOR_CLOSED);
    // The rest of a batch cut with its result is told, before and after.
    let out = d.execute("SELECT n, relleno FROM dbo.celer_big\nSELECT 1", 500).unwrap();
    assert!(out.messages.iter().any(|m| m.starts_with("Lo que quede del lote")), "{:?}", out.messages);
    let out = d.execute("SELECT 2", 10).unwrap();
    assert!(out.messages.iter().any(|m| m.starts_with("Lo que quedaba del lote anterior no se ejecutó")), "{:?}", out.messages);

    // A #temp table and an open transaction (autocommit mode, BEGIN TRAN) across an abandoned cursor.
    let spid = scalar(d, "SELECT @@SPID");
    d.execute("CREATE TABLE #celer_tmp (id int); INSERT INTO #celer_tmp VALUES (1)", 10).unwrap();
    let out = d.execute("BEGIN TRAN; INSERT INTO #celer_tmp VALUES (2)", 10).unwrap();
    assert!(out.in_transaction);
    page(d);
    let t0 = Instant::now();
    let out = d.execute("SELECT COUNT(*), @@TRANCOUNT, @@SPID FROM #celer_tmp", 10).unwrap();
    eprintln!("#temp y transacción tras el cursor abandonado: {} ms; {:?}", t0.elapsed().as_millis(), out.messages);
    let row: Vec<String> = out.results[0].rows[0].iter().map(txt).collect();
    assert_eq!(row, vec!["2".to_string(), "1".to_string(), spid.clone()]);
    assert!(out.in_transaction);
    d.rollback().unwrap();
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM #celer_tmp"), "1");

    // EXECUTE AS is session state: the session keeps its connection across a cut.
    d.execute("GRANT SELECT ON dbo.celer_big TO guest; EXECUTE AS USER = 'guest'", 10).unwrap();
    page(d);
    assert_eq!(scalar(d, "SELECT USER_NAME()"), "guest");
    assert_eq!(scalar(d, "SELECT @@SPID"), spid);
    d.execute("REVERT", 10).unwrap();

    // Manual mode keeps its transaction across a cut too.
    d.set_autocommit(false).unwrap();
    d.execute("INSERT INTO #celer_tmp VALUES (3)", 10).unwrap();
    page(d);
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM #celer_tmp"), "2");
    assert_eq!(scalar(d, "SELECT @@SPID"), spid);
    assert!(!d.rollback().unwrap());
    d.set_autocommit(true).unwrap();
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM #celer_tmp"), "1");

    // A closed session without state of its own leaves its connection to the next one: no new login.
    let mut a = mssql("tempdb").unwrap();
    let spid_a = scalar(&mut a, "SELECT @@SPID");
    drop(a);
    let t0 = Instant::now();
    let mut b = mssql("tempdb").unwrap();
    let reused = t0.elapsed().as_millis();
    assert_eq!(scalar(&mut b, "SELECT @@SPID"), spid_a, "la sesión nueva debía reutilizar la conexión libre");
    eprintln!("sesión nueva con la conexión libre de otra: {reused} ms");
    assert_eq!(b.current_database().unwrap(), "tempdb");
}

/// Detener and the time limit cut a statement with ATTENTION and keep the session's connection: an open manual
/// transaction survives (same SPID, @@TRANCOUNT 1, its rows), as in SSMS (#146). A cut in the middle of a long value
/// may leave the stream out of step: then the connection is dropped and the session says so, but never answers from
/// a desynchronised stream.
#[test]
fn mssql_cancel_keeps_the_transaction() {
    let Some(mut d) = mssql("tempdb") else { return };
    let d: &mut dyn Driver = &mut d;
    d.execute("IF OBJECT_ID('dbo.celer_cancel_tx') IS NOT NULL DROP TABLE dbo.celer_cancel_tx; CREATE TABLE dbo.celer_cancel_tx (id int)", 10).unwrap();
    d.set_autocommit(false).unwrap();
    d.execute("INSERT INTO dbo.celer_cancel_tx VALUES (1)", 10).unwrap();
    let spid = scalar(d, "SELECT @@SPID");
    let kept = |d: &mut dyn Driver, what: &str| {
        let row: Vec<String> = all_rows(d, "SELECT @@TRANCOUNT, @@SPID, (SELECT COUNT(*) FROM dbo.celer_cancel_tx)").1[0].iter().map(txt).collect();
        assert_eq!(row, vec!["1".to_string(), spid.clone(), "1".to_string()], "{what}: the transaction and its connection are kept");
    };
    // The time limit (Ajustes › Ejecución), then Detener.
    let t0 = Instant::now();
    let cancel = d.canceller();
    let r = crate::session::with_deadline(cancel, 2, || d.execute("WAITFOR DELAY '00:00:30'", 10));
    assert_eq!(r.err().as_deref(), Some(crate::session::timeout_error(2).as_str()));
    assert!(t0.elapsed() < Duration::from_secs(10), "{:?}", t0.elapsed());
    kept(d, "time limit");
    let cancel = d.canceller();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(800));
        cancel();
    });
    let err = d.execute("UPDATE dbo.celer_cancel_tx SET id = id; WAITFOR DELAY '00:00:30'", 10).expect_err("cancelled").to_string();
    t.join().unwrap();
    assert_eq!(err, "Consulta cancelada por el usuario");
    kept(d, "Detener");
    // Cut while a 40 MB value streams: kept and in step, or dropped and said so; never a wrong answer.
    let cancel = d.canceller();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        cancel();
    });
    let r = d.execute("SELECT REPLICATE(CONVERT(nvarchar(max), N'x'), 20000000) AS v FROM (SELECT TOP 20 1 AS k FROM sys.all_objects) q", 10);
    t.join().unwrap();
    let err = r.map(|_| String::new()).unwrap_or_else(|e| e.to_string());
    eprintln!("cancelar a mitad de un valor largo: {err}");
    if err == "Consulta cancelada por el usuario" {
        kept(d, "cut mid-value");
    } else {
        let after = d.execute("SELECT 1", 10);
        eprintln!("  la siguiente: {:?}", after.as_ref().map(|o| o.messages.clone()).map_err(|e| e.to_string()));
    }
    let _ = d.rollback();
    d.set_autocommit(true).unwrap();
    let _ = d.execute("IF OBJECT_ID('dbo.celer_cancel_tx') IS NOT NULL DROP TABLE dbo.celer_cancel_tx", 10);
}

/// "cols → table(cols)": the format the interface reads FK nodes with.
fn regex_lite(detail: &str) -> bool {
    let Some((left, right)) = detail.split_once('→') else { return false };
    !left.trim().is_empty() && right.trim_end().ends_with(')') && right.contains('(')
}

/// Two schemas' tables (columns as the driver reports them) and the source's DDL, for the schema comparison.
fn schema_shape(d: &mut dyn Driver, database: &str, source: &str, target: &str) -> serde_json::Value {
    let mut side = |schema: &str| {
        let mut path = vec![database.to_string()];
        if !schema.is_empty() {
            path.push(schema.to_string());
        }
        let folders = d.children(&path).unwrap();
        let folder = folders.iter().find(|n| n.kind == "folder" && n.path.last().map(String::as_str) == Some("tables")).expect("tablas").path.clone();
        let objs: Vec<ObjectRef> = d.children(&folder).unwrap().into_iter().filter_map(|n| n.obj).filter(|o| o.kind == "table").collect();
        let mut tables = vec![];
        let mut ddl = serde_json::Map::new();
        for o in objs {
            let columns = d.table_columns(&o).unwrap();
            ddl.insert(o.name.clone(), json!(d.ddl(&o).unwrap()));
            tables.push(json!({ "name": o.name, "columns": columns }));
        }
        (tables, ddl)
    };
    let (src, ddl) = side(source);
    let (dst, _) = side(target);
    json!({ "source": src, "target": dst, "sourceDdl": ddl, "schema": target, "sourceSchema": source })
}

// ───────────────────────────────────────────────────────────────── Informix (DRDA and JDBC)

type Connect = dyn Fn(ConnConfig) -> anyhow::Result<Box<dyn Driver>>;

fn informix_cfg() -> Option<(ConnConfig, String)> {
    let s = spec("CELER_INFORMIX_TEST")?;
    let lib = std::env::var("CELER_IBM_LIB").ok()?;
    // Celer's db2dsdriver.cfg (no reconnection by the CLI driver itself), as the app writes it in its data folder.
    crate::drivers::use_cli_cfg_dir(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/celer-engine-tests")));
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Informix;
    cfg.host = get(&s, "host");
    cfg.port = get(&s, "port").parse().ok();
    cfg.user = get(&s, "user");
    cfg.password = Some(get(&s, "password"));
    cfg.database = get(&s, "database");
    Some((cfg, lib))
}

/// Informix over JDBC: the connection, and Java with the driver's jars.
fn informix_jdbc_cfg() -> Option<(ConnConfig, crate::jdbc::Runtime)> {
    let s = spec("CELER_INFORMIX_JDBC_TEST")?;
    let java = std::env::var("CELER_JAVA").ok()?;
    let jars: Vec<std::path::PathBuf> = std::env::split_paths(&std::env::var_os("CELER_JDBC_JARS")?).collect();
    let dir = std::env::temp_dir().join("celer-engine-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let found = crate::drivers::find_java(Some(&java), &dir, false);
    let java_major = found.first().map(|j| j.major).expect("la versión de CELER_JAVA");
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Informix;
    cfg.informix_mode = "jdbc".into();
    cfg.host = get(&s, "host");
    cfg.port = get(&s, "port").parse().ok();
    cfg.user = get(&s, "user");
    cfg.password = Some(get(&s, "password"));
    cfg.database = get(&s, "database");
    cfg.instance = get(&s, "server");
    Some((cfg, crate::jdbc::Runtime { java: java.into(), java_major, driver_class: crate::drivers::INFORMIX_JDBC.class.into(), jars, dir }))
}

fn drda_connect(lib: String) -> Box<Connect> {
    Box::new(move |cfg| Ok(Box::new(crate::odbc_driver::OdbcDriver::connect(cfg, lib.clone())?) as Box<dyn Driver>))
}

fn jdbc_connect(rt: crate::jdbc::Runtime) -> Box<Connect> {
    Box::new(move |cfg| Ok(Box::new(crate::jdbc::connect(cfg, rt.clone())?) as Box<dyn Driver>))
}

const INFORMIX_SEED: &str = "DROP TABLE IF EXISTS celer_t;
DROP TABLE IF EXISTS celer_p;
CREATE TABLE celer_p (id INT PRIMARY KEY, nombre VARCHAR(50) NOT NULL);
INSERT INTO celer_p VALUES (1, 'Uno');
INSERT INTO celer_p VALUES (2, 'Dos');
CREATE TABLE celer_t (id INT PRIMARY KEY, nombre VARCHAR(100) NOT NULL, activo BOOLEAN, alta DATE,
  importe DECIMAL(12,2), notas LVARCHAR(2000), parent_id INT REFERENCES celer_p(id), momento DATETIME YEAR TO MINUTE);
INSERT INTO celer_t VALUES (1, 'Ana Ruiz', 't', MDY(1, 15, 2024), 120.50, 'nota 50% off', 1, DATETIME(2024-01-15 10:30) YEAR TO MINUTE);
INSERT INTO celer_t VALUES (2, 'Luis Peña', 'f', MDY(2, 20, 2024), 0.00, NULL, 2, NULL);
INSERT INTO celer_t VALUES (3, 'Zoë Martín', 't', NULL, -5.25, '[corchetes]', NULL, NULL);
INSERT INTO celer_t VALUES (4, 'O''Neil', NULL, MDY(12, 31, 2023), 99999.99, '', 1, NULL)";

#[test]
fn informix_engine() {
    let Some((cfg, lib)) = informix_cfg() else { return };
    informix_suite("DRDA", cfg, &drda_connect(lib));
}

#[test]
fn informix_jdbc_engine() {
    let Some((cfg, rt)) = informix_jdbc_cfg() else { return };
    let t0 = Instant::now();
    let mut d = jdbc_connect(rt.clone())(cfg.clone()).expect("conexión Informix por JDBC");
    println!("JDBC: Java arrancado y conectado en {:?}", t0.elapsed());
    let t1 = Instant::now();
    let again = jdbc_connect(rt.clone())(cfg.clone()).expect("segunda conexión por JDBC");
    println!("JDBC: otra conexión con Java ya en marcha: {:?}", t1.elapsed());
    drop(again);
    // JDBC brings Informix's own types: BOOLEAN is a boolean, not DRDA's SMALLINT.
    d.execute("DROP TABLE IF EXISTS jt; CREATE TABLE jt (b BOOLEAN, i8 INT8, f FLOAT, m MONEY(8,2), t TEXT, bt BYTE, iv INTERVAL DAY TO SECOND)", 10).unwrap();
    d.execute("INSERT INTO jt (b, i8, f, m, iv) VALUES ('t', 9007199254740993, 1.5, 12.34, INTERVAL(1 02:03:04) DAY TO SECOND)", 10).unwrap();
    d.execute("INSERT INTO jt (b) VALUES (NULL)", 10).unwrap();
    let (cols, rows) = all_rows(d.as_mut(), "SELECT * FROM jt ORDER BY 1");
    println!("JDBC tipos: {:?}", cols.iter().map(|c| (&c.name, &c.type_name, c.kind)).collect::<Vec<_>>());
    println!("JDBC filas: {:?}", rows.iter().map(|r| r.iter().map(txt).collect::<Vec<_>>()).collect::<Vec<_>>());
    let full = rows.iter().find(|r| !matches!(r[0], Cell::Null)).unwrap();
    assert!(matches!(full[0], Cell::Bool(true)), "{:?}", full[0]);
    assert_eq!(txt(&full[1]), "9007199254740993", "INT8 beyond JavaScript's safe integers, exact");
    assert_eq!(txt(&full[3]), "12.34");
    assert!(rows.iter().any(|r| r.iter().all(|c| matches!(c, Cell::Null))), "a row of NULLs");
    drop(d);
    informix_suite("JDBC", cfg, &jdbc_connect(rt));
}

/// Two JDBC sessions: while one is being cancelled (the bridge may have to cut its connection), the other keeps
/// answering; the cancelled one works again afterwards, and a transaction lost with a cut connection is reported.
/// `proxied` reaches the server through Docker's port proxy, which may drop the TCP urgent data of Informix's cancel.
#[test]
fn informix_jdbc_sessions() {
    let Some((cfg, rt)) = informix_jdbc_cfg() else { return };
    let mut slow_cfg = cfg.clone();
    if let Some(proxied) = spec("CELER_INFORMIX_JDBC_TEST").map(|s| get(&s, "proxied")).filter(|h| !h.is_empty()) {
        slow_cfg.host = proxied;
    }
    let connect = jdbc_connect(rt.clone());
    let mut a = connect(slow_cfg.clone()).expect("sesión A");
    let mut b = connect(cfg).expect("sesión B");
    let _guard = watchdog("dos sesiones JDBC", 180);
    a.execute("DROP TABLE IF EXISTS jtx; CREATE TABLE jtx (n INT)", 1).unwrap();
    a.set_autocommit(false).unwrap();
    a.execute("INSERT INTO jtx VALUES (1)", 1).unwrap();
    let cancel = a.canceller();
    let worker = std::thread::spawn(move || {
        let r = a.execute("SELECT COUNT(*) FROM systables a, systables b, systables c, systables d, systables e", 10).map(|_| ());
        (a, r, Instant::now())
    });
    std::thread::sleep(Duration::from_millis(800));
    let cancelled_at = Instant::now();
    cancel();
    // B answers all the while.
    let mut slowest = Duration::ZERO;
    let mut answers = 0;
    while !worker.is_finished() && cancelled_at.elapsed() < Duration::from_secs(30) {
        let t = Instant::now();
        assert_eq!(scalar(b.as_mut(), "SELECT COUNT(*) FROM systables WHERE tabid = 1"), "1");
        slowest = slowest.max(t.elapsed());
        answers += 1;
        std::thread::sleep(Duration::from_millis(100));
    }
    let (mut a, r, ended) = worker.join().unwrap();
    let err = r.expect_err("la consulta lenta debía cancelarse").to_string();
    let stopped = ended.duration_since(cancelled_at);
    let cut = err.contains("se reabre la conexión");
    println!(
        "JDBC cancelar: paró en {stopped:?} ({}); la otra sesión respondió {answers} veces mientras, la más lenta en {slowest:?}\n  {}",
        if cut { "el servidor no obedeció: conexión cortada y reabierta" } else { "cancelada por el servidor" },
        err.replace('\n', " · ")
    );
    assert!(stopped < Duration::from_secs(15), "cancelar tardó {stopped:?}");
    assert!(answers > 0 && slowest < Duration::from_secs(3), "la otra sesión no respondió a tiempo ({answers}, {slowest:?})");
    if cut {
        assert!(err.contains("transacción"), "se perdió una transacción abierta y debe decirlo: {err}");
    }
    // A works again (a new connection when it was cut: the insert is gone either way after a rollback).
    a.rollback().ok();
    assert_eq!(scalar(a.as_mut(), "SELECT COUNT(*) FROM jtx"), "0");
    a.set_autocommit(true).unwrap();
    drop(a);

    // The same under the guard, in Automático with BEGIN WORK and a SET (#229): when the bridge has to cut the
    // connection, the cancel says what went with it, and a later COMMIT has no transaction to report as saved.
    let connector: Connector = std::sync::Arc::new(move || Ok(Box::new(crate::jdbc::connect(slow_cfg.clone(), rt.clone())?) as Box<dyn Driver>));
    let mut g = guarded(DbKind::Informix, &connector, "", "");
    g.execute("SET LOCK MODE TO WAIT 7; BEGIN WORK; INSERT INTO jtx VALUES (10)", 1).unwrap();
    let cancel = g.canceller();
    let worker = std::thread::spawn(move || {
        let r = g.execute("SELECT COUNT(*) FROM systables a, systables b, systables c, systables d, systables e", 10).map(|_| ());
        (g, r)
    });
    std::thread::sleep(Duration::from_millis(800));
    cancel();
    let (mut g, r) = worker.join().unwrap();
    let err = r.expect_err("la consulta lenta debía cancelarse").to_string();
    println!("JDBC cancelar con la sesión vigilada: {}", err.replace('\n', " · "));
    if err.contains("se reabre la conexión") {
        assert!(err.starts_with("SESSION_LOST:") && err.contains("transacción") && err.contains("SET"), "{err}");
        assert!(g.session_state().is_empty(), "the state went with the old connection");
        g.execute("INSERT INTO jtx VALUES (100)", 1).unwrap();
        assert!(g.execute("COMMIT WORK", 1).is_err(), "no transaction is open to commit");
        assert_eq!(scalar(&mut g, "SELECT COUNT(*) FROM jtx"), "1", "only the row inserted after the loss");
    } else {
        g.execute("ROLLBACK WORK", 1).unwrap();
    }
    g.execute("DROP TABLE jtx", 1).unwrap();
}

fn informix_suite(via: &str, cfg: ConnConfig, connect: &Connect) {
    println!("── Informix por {via}");
    let mut d = connect(cfg.clone()).unwrap_or_else(|e| panic!("conexión Informix por {via}: {e}"));
    let d: &mut dyn Driver = d.as_mut();
    let db = d.current_database().unwrap();
    assert_eq!(db.trim(), "celer");
    println!("servidor: {}", d.server_info().unwrap());
    d.execute(INFORMIX_SEED, 10).unwrap();

    // Types as the grid gets them.
    let (cols, rows) = all_rows(d, "SELECT * FROM celer_t ORDER BY id");
    assert_eq!(rows.len(), 4);
    println!("columnas: {:?}", cols.iter().map(|c| (&c.name, &c.type_name, c.kind)).collect::<Vec<_>>());
    println!("fila 1: {:?}", rows[0].iter().map(txt).collect::<Vec<_>>());
    assert_eq!(txt(&rows[2][1]), "Zoë Martín");
    assert_eq!(txt(&rows[1][1]), "Luis Peña");
    // Over DRDA a BOOLEAN arrives as SMALLINT (0 / 1): what every DRDA client shows.
    assert!(matches!(cols[2].kind, ColKind::Bool | ColKind::Number), "BOOLEAN: {:?}", cols[2]);
    assert_eq!(cols[3].kind, ColKind::Date, "DATE");
    assert_eq!(cols[4].kind, ColKind::Number, "DECIMAL");

    // Metadata: databases, tables, FK format, columns, DDL, completion.
    let p = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let root = d.children(&[]).unwrap();
    assert!(root.iter().any(|n| n.name.trim() == "celer"), "{:?}", root.iter().map(|n| &n.name).collect::<Vec<_>>());
    let folders = d.children(&p(&["celer"])).unwrap();
    let tables_folder = folders.iter().find(|n| n.kind == "folder" && n.path.last().map(String::as_str) == Some("tables")).unwrap_or_else(|| panic!("carpeta de tablas: {:?}", folders.iter().map(|n| (&n.name, &n.path)).collect::<Vec<_>>()));
    let tables = d.children(&tables_folder.path).unwrap();
    let t_node = tables.iter().find(|n| n.name == "celer_t").expect("celer_t");
    let obj = t_node.obj.clone().unwrap();
    let fks = d.children(&[t_node.path.clone(), vec!["fks".into()]].concat()).unwrap();
    let fk = fks.iter().find(|n| n.kind == "key").expect("la clave foránea");
    assert!(regex_lite(fk.detail.as_deref().unwrap_or("")), "detalle de FK: {:?}", fk.detail);
    assert_eq!(fk.obj.as_ref().unwrap().name, "celer_p");
    assert_eq!(fk.detail.as_deref(), Some("parent_id → celer_p(id)"));
    // The table viewer asks in the other engines' order [db, owner, "tables", table, …].
    let owner = obj.schema.clone();
    let viewer_fks = d.children(&p(&["celer", &owner, "tables", "celer_t", "fks"])).unwrap();
    assert_eq!(viewer_fks.len(), 1, "claves pedidas por el visor de tablas");
    let viewer_idx = d.children(&p(&["celer", &owner, "tables", "celer_t", "indexes"])).unwrap();
    assert!(!viewer_idx.is_empty(), "índices pedidos por el visor de tablas");
    let columns = d.table_columns(&obj).unwrap();
    assert!(columns[0].primary_key, "{columns:?}");
    assert!(d.ddl(&obj).unwrap().to_uppercase().contains("CREATE TABLE"));
    assert!(d.completion("celer").unwrap().tables.iter().any(|t| t.name == "celer_t"));
    // Every key of the database at once (the E-R diagram), as the explorer gives them table by table.
    informix_schema_fks(via, d);
    // Keys in the DDL: the primary key in its own order, UNIQUE and FOREIGN KEY constraints.
    d.execute("DROP TABLE IF EXISTS ddl_c; DROP TABLE IF EXISTS ddl_p; CREATE TABLE ddl_p (a INT, b INT, PRIMARY KEY (b, a));
               CREATE TABLE ddl_c (id INT PRIMARY KEY, code CHAR(5) UNIQUE, pb INT, pa INT, FOREIGN KEY (pb, pa) REFERENCES ddl_p ON DELETE CASCADE)", 10).unwrap();
    let ddl_of = |d: &mut dyn Driver, name: &str| d.ddl(&ObjectRef { database: "celer".into(), schema: owner.clone(), name: name.into(), kind: "table".into() }).unwrap();
    let p_ddl = ddl_of(d, "ddl_p");
    assert!(p_ddl.contains("PRIMARY KEY (b, a)"), "{p_ddl}");
    d.execute("DROP TABLE IF EXISTS ddl_iv; CREATE TABLE ddl_iv (d INTERVAL DAY(5) TO HOUR, m INTERVAL MINUTE TO FRACTION(3))", 10).unwrap();
    let iv_ddl = ddl_of(d, "ddl_iv");
    assert!(iv_ddl.contains("d INTERVAL DAY(5) TO HOUR") && iv_ddl.contains("m INTERVAL MINUTE TO FRACTION(3)"), "{iv_ddl}");
    let c_ddl = ddl_of(d, "ddl_c");
    assert!(c_ddl.contains("UNIQUE (code)") && c_ddl.contains(&format!("FOREIGN KEY (pb, pa) REFERENCES {owner}.ddl_p (b, a) ON DELETE CASCADE")), "{c_ddl}");

    // Paging and closing a cursor half way.
    d.execute("DROP TABLE IF EXISTS many; CREATE TABLE many (n INT)", 10).unwrap();
    d.execute("INSERT INTO many SELECT FIRST 3000 ROW_NUMBER() OVER (ORDER BY a.tabid) FROM systables a, systables b", 10)
        .or_else(|_| {
            // Older servers: build it with a procedure-free loop of inserts.
            for i in 1..=3000 {
                d.execute(&format!("INSERT INTO many VALUES ({i})"), 1)?;
            }
            Ok::<_, anyhow::Error>(Default::default())
        })
        .unwrap();
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM many"), "3000");
    let out = d.execute("SELECT n FROM many ORDER BY n", 1000).unwrap();
    assert!(out.results[0].has_more && out.results[0].rows.len() == 1000);
    let f = d.fetch(1500).unwrap();
    assert_eq!(f.rows.len(), 1500);
    d.close_cursor().unwrap();
    // Statements behind a paged result: told when it opens, and when they are dropped.
    let out = d.execute("SELECT n FROM many; DELETE FROM many WHERE n = 1", 500).unwrap();
    assert!(out.messages.iter().any(|m| m.starts_with("Queda 1 sentencia")), "{:?}", out.messages);
    let out = d.execute("SELECT COUNT(*) FROM many", 10).unwrap();
    assert!(out.messages.iter().any(|m| m.starts_with("No se ejecutó 1 sentencia")), "{:?}", out.messages);
    assert_eq!(txt(&out.results[0].rows[0][0]), "3000");

    // Transactions.
    d.set_autocommit(false).unwrap();
    let out = d.execute("DELETE FROM many WHERE n > 2990", 10).unwrap();
    assert!(out.in_transaction, "en modo manual hay transacción abierta");
    assert!(!d.rollback().unwrap());
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM many"), "3000");
    d.execute("DELETE FROM many WHERE n > 2990", 10).unwrap();
    d.commit().unwrap();
    d.set_autocommit(true).unwrap();
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM many"), "2990");
    // Over DRDA the IBM CLI and over JDBC the bridge are told to roll back before they disconnect.
    assert_close_never_commits(d, connect(cfg.clone()).unwrap(), "DELETE FROM many WHERE n > 2980", "SELECT COUNT(*) FROM many WHERE n >= 0");

    // Errors with the server's message.
    let err = d.execute("SELECT nope FROM celer_t", 10).unwrap_err().to_string();
    assert!(!err.is_empty(), "{err}");
    println!("error de ejemplo: {err}");

    // DATETIME and DATE: what the grid shows is accepted back as it is.
    // DATETIME qualifiers: DRDA sends every one as a TIMESTAMP (six fraction digits); the interface fits the value
    // to the column (from the catalog) when it writes it: checked below with the generated SQL ("dt").
    d.execute("DROP TABLE IF EXISTS dt; CREATE TABLE dt (id INT PRIMARY KEY, a DATETIME YEAR TO FRACTION(5), b DATETIME YEAR TO SECOND, c DATE, h DATETIME HOUR TO SECOND, m DATETIME YEAR TO MINUTE, f DATETIME YEAR TO FRACTION(3))", 10).unwrap();
    d.execute("INSERT INTO dt VALUES (1, DATETIME(2024-03-15 10:20:30.12345) YEAR TO FRACTION(5), DATETIME(2024-03-15 10:20:30) YEAR TO SECOND, MDY(3, 15, 2024), DATETIME(08:30:00) HOUR TO SECOND, DATETIME(2024-03-15 10:20) YEAR TO MINUTE, DATETIME(2024-03-15 10:20:30.5) YEAR TO FRACTION(3))", 10).unwrap();
    let (_, dt) = all_rows(d, "SELECT a, b, c, h, m, f FROM dt");
    println!("fechas: {:?}", dt[0].iter().map(txt).collect::<Vec<_>>());
    let dt_obj = ObjectRef { database: "celer".into(), schema: obj.schema.clone(), name: "dt".into(), kind: "table".into() };

    // Cancel a long statement.
    let e = d.execute("SELECT * FROM celer_secret_42", 10).expect_err("tabla inexistente").to_string();
    crate::errlog::assert_scrubbed(&format!("Informix {via}"), &e, "celer_secret_42");
    // (The user is "informix", which the product name holds too: not a check here.)
    crate::assert_report_banner(&format!("Informix {via}"), &d.server_info().unwrap(), &[&cfg.host, &cfg.password.clone().unwrap_or_default()]);
    assert_cancel(d, "SELECT COUNT(*) FROM systables a, systables b, systables c, systables d, systables e");
    assert_timeout(d, "SELECT COUNT(*) FROM systables a, systables b, systables c, systables d, systables e");

    // The SQL the interface writes, run for real.
    let mut shape = json!({ "kind": "informix", "t": table_shape(d, &obj), "dt": table_shape(d, &dt_obj) });
    d.execute("DROP TABLE IF EXISTS dc_a; DROP TABLE IF EXISTS dc_b;
               CREATE TABLE dc_a (id INT PRIMARY KEY, nombre VARCHAR(50), activo BOOLEAN, alta DATE, importe DECIMAL(10,2), momento DATETIME YEAR TO MINUTE);
               CREATE TABLE dc_b (id SERIAL PRIMARY KEY, nombre VARCHAR(50), activo BOOLEAN, alta DATE, importe DECIMAL(10,2), momento DATETIME YEAR TO MINUTE);
               INSERT INTO dc_a VALUES (1, 'Ana', 't', MDY(1, 1, 2024), 1.50, DATETIME(2024-01-01 10:00) YEAR TO MINUTE);
               INSERT INTO dc_a VALUES (2, 'Luis', 'f', NULL, NULL, NULL);
               INSERT INTO dc_a VALUES (4, 'Zoë', NULL, MDY(12, 31, 2024), -2.25, DATETIME(2024-12-31 23:59) YEAR TO MINUTE);
               INSERT INTO dc_b VALUES (1, 'Ana', 't', MDY(1, 1, 2024), 1.50, NULL);
               INSERT INTO dc_b VALUES (2, 'Luís', 't', NULL, 3.00, NULL);
               INSERT INTO dc_b VALUES (3, 'Viejo', 't', NULL, NULL, NULL)", 10).unwrap();
    let dc_b = ObjectRef { database: "celer".into(), schema: obj.schema.clone(), name: "dc_b".into(), kind: "table".into() };
    shape["data"] = json!({
        "source": result_set(d, "SELECT * FROM dc_a ORDER BY id"),
        "target": result_set(d, "SELECT * FROM dc_b ORDER BY id"),
        "key": ["id"],
        "table": d.qualified_name(&dc_b),
        "targetColumns": d.table_columns(&dc_b).unwrap(),
    });
    let statements = generated(shape);
    run_generated(d, &statements);
    let (_, rows) = all_rows(d, "SELECT id, nombre, activo, importe FROM dc_b ORDER BY id");
    // Booleans as true/false or 1/0 (DRDA).
    let got: Vec<String> = rows.iter().map(|r| r.iter().map(txt).collect::<Vec<_>>().join("|")).collect();
    let norm = |s: &str| s.replace("|true|", "|1|").replace("|false|", "|0|");
    assert_eq!(got.iter().map(|g| norm(g)).collect::<Vec<_>>(), vec!["1|Ana|1|1.50", "2|Luis|0|NULL", "3|Viejo|1|NULL", "4|Zoë|NULL|-2.25"]);
    // DATETIME YEAR TO MINUTE values written by the script (fitted to the qualifier).
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM dc_b WHERE id = 1 AND momento = DATETIME(2024-01-01 10:00) YEAR TO MINUTE"), "1");
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM dc_b WHERE id = 4 AND momento = DATETIME(2024-12-31 23:59) YEAR TO MINUTE"), "1");

    // Startup script: run on connect; a broken one says so.
    let mut cfg = cfg;
    cfg.startup_sql = "SET LOCK MODE TO WAIT 5".into();
    let mut s = connect(cfg.clone()).unwrap();
    assert_eq!(scalar(s.as_mut(), "SELECT COUNT(*) FROM celer_t"), "5", "4 seeded, one deleted, one inserted, one upserted");
    cfg.startup_sql = "SELEC 1".into();
    let err = connect(cfg.clone()).err().expect("script erróneo").to_string();
    assert!(err.contains("script de inicio"), "{err}");

    // Another database: the session reconnects there and back.
    d.use_database("sysmaster").unwrap();
    assert_eq!(d.current_database().unwrap().trim(), "sysmaster");
    d.use_database("celer").unwrap();
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM celer_t"), "5");
}

/// Reading 200,000 rows the way "Cargar todo" does (pages of 5,000), over DRDA and over JDBC with several fetch
/// buffers. The numbers go to the log and to target-informix-speed.txt (an artifact of the engines workflow).
#[test]
fn informix_speed() {
    let mut runs: Vec<(String, Box<dyn Fn() -> Box<dyn Driver>>)> = Vec::new();
    if let Some((cfg, lib)) = informix_cfg() {
        let connect = drda_connect(lib);
        runs.push(("DRDA (IBM CLI)".into(), Box::new(move || connect(cfg.clone()).unwrap())));
    }
    if let Some((cfg, rt)) = informix_jdbc_cfg() {
        let variants: [(&str, &str, bool); 6] = [
            ("JDBC, como lo usa Celer", "", true),
            ("JDBC, FET_BUF_SIZE del driver", "FET_BUF_SIZE=0", false),
            ("JDBC, FET_BUF_SIZE=32767", "FET_BUF_SIZE=32767", false),
            ("JDBC, FET_BUF_SIZE=262144", "FET_BUF_SIZE=262144", false),
            ("JDBC, FET_BUF_SIZE=1048576", "FET_BUF_SIZE=1048576", false),
            ("JDBC, FET_BUF_SIZE=4194304", "FET_BUF_SIZE=4194304", false),
        ];
        for (name, extra, page_fetch) in variants {
            let (mut cfg, rt) = (cfg.clone(), rt.clone());
            cfg.extra = extra.into();
            runs.push((name.into(), Box::new(move || Box::new(crate::jdbc::connect_tuned(cfg.clone(), rt.clone(), page_fetch).unwrap()) as Box<dyn Driver>)));
        }
    }
    if runs.is_empty() {
        return;
    }
    // The table, once: a RAW table (no logging for 200,000 inserts) filled from a cross join of digits.
    {
        let mut d = (runs[0].1)();
        let d = d.as_mut();
        let ready = d.execute("SELECT COUNT(*) FROM perf", 1).ok().and_then(|o| o.results.first().map(|r| txt(&r.rows[0][0]))).is_some_and(|n| n == "200000");
        if !ready {
            d.execute("DROP TABLE IF EXISTS perf; DROP TABLE IF EXISTS digits; CREATE TABLE digits (n INT)", 1).unwrap();
            for i in 0..10 {
                d.execute(&format!("INSERT INTO digits VALUES ({i})"), 1).unwrap();
            }
            d.execute("CREATE RAW TABLE perf (id INT, nombre VARCHAR(40), importe DECIMAL(12,2), alta DATE, momento DATETIME YEAR TO SECOND, activo BOOLEAN, notas LVARCHAR(200))", 1).unwrap();
            d.execute(
                "INSERT INTO perf SELECT a.n + b.n * 10 + c.n * 100 + e.n * 1000 + f.n * 10000 + g.n * 100000, \
                   'nombre ' || TRIM(CAST(a.n + b.n * 10 + c.n * 100 AS VARCHAR(12))), (a.n + b.n * 10 + c.n * 100 + e.n * 1000) / 7.0, \
                   MDY(1 + b.n, 1 + c.n, 2000 + e.n), DATETIME(2024-01-01 00:00:00) YEAR TO SECOND + (a.n + b.n * 10) UNITS MINUTE, \
                   CASE WHEN a.n > 4 THEN 't' ELSE 'f' END, 'una nota algo más larga para que la fila pese lo normal ' || TRIM(CAST(f.n AS VARCHAR(2))) \
                 FROM digits a, digits b, digits c, digits e, digits f, digits g WHERE g.n < 2",
                1,
            )
            .unwrap();
        }
        assert_eq!(scalar(d, "SELECT COUNT(*) FROM perf"), "200000");
    }
    let read_all = |d: &mut dyn Driver| {
        let t0 = Instant::now();
        let out = d.execute("SELECT * FROM perf", 5000).unwrap();
        let mut n = out.results[0].rows.len();
        let mut more = out.results[0].has_more;
        while more {
            let f = d.fetch(5000).unwrap();
            n += f.rows.len();
            more = f.has_more;
        }
        assert_eq!(n, 200_000);
        t0.elapsed()
    };
    let mut report = vec![format!("{:<34} {:>11} {:>10} {:>10} {:>10}", "200.000 filas, páginas de 5.000", "conexión", "mejor", "mediana", "filas/s")];
    for (name, open) in &runs {
        let t0 = Instant::now();
        let mut d = open();
        let connect = t0.elapsed();
        read_all(d.as_mut()); // warm-up: server cache, JIT
        let mut times: Vec<Duration> = (0..3).map(|_| read_all(d.as_mut())).collect();
        times.sort();
        let (best, median) = (times[0], times[1]);
        report.push(format!("{name:<34} {:>8} ms {:>7} ms {:>7} ms {:>10.0}", connect.as_millis(), best.as_millis(), median.as_millis(), 200_000.0 / median.as_secs_f64()));
    }
    let text = report.join("\n");
    println!("\n{text}\n");
    let _ = std::fs::write(engine_out("target-informix-speed.txt"), text);
}

// ───────────────────────────────────────────────────────────────── reconnection and the pool (guard.rs)

use crate::guard::{Connector, Guarded, Opts, RECOVERED};

/// A watched session, as the interface opens them (`key` "" = without the generic pool).
fn guarded(kind: DbKind, connect: &Connector, key: &str, database: &str) -> Guarded {
    Guarded::open(connect.clone(), Opts { kind, owner: format!("engine-test-{key}"), key: key.into(), database: database.into(), autocommit: true }).expect("sesión vigilada")
}

/// The connection a SQL Server session runs on. SQL Server gives a killed session's SPID to the next login, so the
/// SPID alone does not tell two connections apart; `connection_id` is new for every connection.
const MSSQL_CONN_ID: &str = "SELECT CONVERT(varchar(36), connection_id) FROM sys.dm_exec_connections WHERE session_id = @@SPID AND parent_connection_id IS NULL";

/// Ends a SQL Server session from another one (KILL), as a DBA or a failover would; returns its connection's
/// `connection_id`.
fn mssql_kill(admin: &mut dyn Driver, g: &mut Guarded) -> String {
    let spid = scalar(g, "SELECT @@SPID");
    let conn = scalar(g, MSSQL_CONN_ID);
    admin.execute(&format!("KILL {spid}"), 10).unwrap_or_else(|e| panic!("KILL {spid}: {e}"));
    std::thread::sleep(Duration::from_millis(500));
    conn
}

/// A session killed on the server comes back on its own when nothing would be lost (the read runs again, the output
/// says so), says so when a transaction or #temp tables went with it, never repeats a write, and is checked before
/// use after a pause.
#[test]
fn mssql_reconnects() {
    let Some(cfg) = mssql_cfg("tempdb") else { return };
    let Some(mut admin) = mssql("master") else { return };
    let connect: Connector = std::sync::Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::mssql::MssqlDriver::connect(cfg.clone())?) as Box<dyn Driver>) });
    let mut g = guarded(DbKind::Mssql, &connect, "", "tempdb");

    let killed = mssql_kill(&mut admin, &mut g);
    let t0 = Instant::now();
    let out = g.execute(&format!("SELECT ({MSSQL_CONN_ID}), DB_NAME()"), 10).unwrap_or_else(|e| panic!("tras KILL: {e}"));
    eprintln!("SQL Server, sesión terminada con KILL: {} ms; {:?}", t0.elapsed().as_millis(), out.messages);
    assert_ne!(txt(&out.results[0].rows[0][0]), killed, "otra conexión");
    assert_eq!(txt(&out.results[0].rows[0][1]), "tempdb", "en la misma base");
    assert!(out.messages.iter().any(|m| m.starts_with(RECOVERED)), "{:?}", out.messages);

    // A transaction and a #temp table are never lost in silence.
    let out = g.execute("BEGIN TRAN; CREATE TABLE #celer_rc (a int)", 10).unwrap();
    assert!(out.in_transaction);
    mssql_kill(&mut admin, &mut g);
    let e = g.execute("SELECT 1", 10).unwrap_err().to_string();
    eprintln!("con transacción: {e}");
    assert!(e.starts_with("SESSION_LOST:") && e.contains("transacción"), "{e}");
    assert_eq!(scalar(&mut g, "SELECT @@TRANCOUNT"), "0", "the session goes on, without the transaction");

    // A write is not repeated: it is not known whether it ran.
    g.execute("IF OBJECT_ID('dbo.celer_rc') IS NOT NULL DROP TABLE dbo.celer_rc; CREATE TABLE dbo.celer_rc (a int)", 10).unwrap();
    mssql_kill(&mut admin, &mut g);
    let e = g.execute("INSERT INTO dbo.celer_rc VALUES (1)", 10).unwrap_err().to_string();
    assert!(e.starts_with("CONN_RESET:"), "{e}");
    assert_eq!(scalar(&mut g, "SELECT COUNT(*) FROM dbo.celer_rc"), "0");

    // After a pause (suspension, VPN), the session is checked before use: the statement runs once, on the new one.
    let killed = mssql_kill(&mut admin, &mut g);
    g.pretend_idle(Duration::from_secs(300));
    let out = g.execute(MSSQL_CONN_ID, 10).unwrap();
    assert!(out.messages.first().is_some_and(|m| m.starts_with(RECOVERED) && m.contains("sin usarse")), "{:?}", out.messages);
    assert_ne!(txt(&out.results[0].rows[0][0]), killed, "otra conexión");

    // The interface's check (after the computer wakes up) reconnects too.
    mssql_kill(&mut admin, &mut g);
    let health = g.health(true);
    assert!(health.ok && health.reconnected && health.lost.is_empty(), "{health:?}");
    assert_eq!(scalar(&mut g, "SELECT 1"), "1");
    g.execute("DROP TABLE dbo.celer_rc", 10).unwrap();
}

/// Ends an Informix session from outside, as a DBA would with `onmode -z`: through the SQL admin API
/// (sysadmin:task) or with onmode in the container (CELER_INFORMIX_CONTAINER). false when neither works here.
fn informix_kill(admin: &mut dyn Driver, sid: &str) -> bool {
    let done = match admin.execute(&format!("EXECUTE FUNCTION task('onmode', 'z', '{sid}')"), 10) {
        Ok(out) => {
            eprintln!("task('onmode', 'z', {sid}): {:?}", out.results.first().map(|r| r.rows.iter().map(|row| row.iter().map(txt).collect::<Vec<_>>()).collect::<Vec<_>>()));
            true
        }
        Err(e) => {
            eprintln!("sysadmin:task no disponible ({e}); se prueba onmode en el contenedor");
            match std::env::var("CELER_INFORMIX_CONTAINER") {
                Ok(container) => {
                    let onmode = format!("onmode -z {sid}");
                    Command::new("docker").args(["exec", container.as_str(), "bash", "-lc", onmode.as_str()]).status().is_ok_and(|s| s.success())
                }
                Err(_) => false,
            }
        }
    };
    std::thread::sleep(Duration::from_millis(1500));
    done
}

/// The same for Informix (DRDA and JDBC): reconnection after `onmode -z`, the transaction never lost in silence, and
/// the generic pool (a session closed without state leaves its connection to the next one).
fn informix_reconnect_suite(via: &str, connect: &Connector, admin: &mut dyn Driver) {
    const SID: &str = "SELECT DBINFO('sessionid') FROM systables WHERE tabid = 1";
    let mut g = guarded(DbKind::Informix, connect, "", "celer");
    let sid = scalar(&mut g, SID);
    if !informix_kill(admin, &sid) {
        eprintln!("{via}: no se puede terminar una sesión en este servidor; sin prueba de reconexión");
        return;
    }
    let t0 = Instant::now();
    let out = g.execute(SID, 10).unwrap_or_else(|e| panic!("{via}: tras onmode -z → {e}"));
    eprintln!("{via}: sesión terminada con onmode -z: {} ms; {:?}", t0.elapsed().as_millis(), out.messages);
    assert_ne!(txt(&out.results[0].rows[0][0]), sid, "{via}: otra sesión");
    assert!(out.messages.iter().any(|m| m.starts_with(RECOVERED)), "{via}: {:?}", out.messages);

    // Manual mode with work done: the transaction is lost with the session, and that is said.
    g.set_autocommit(false).unwrap();
    let sid = scalar(&mut g, SID);
    assert!(informix_kill(admin, &sid));
    let e = g.execute("SELECT COUNT(*) FROM systables", 10).unwrap_err().to_string();
    eprintln!("{via}, con transacción: {e}");
    assert!(e.starts_with("SESSION_LOST:") && e.contains("transacción"), "{via}: {e}");
    assert_eq!(scalar(&mut g, "SELECT 1 FROM systables WHERE tabid = 1"), "1", "{via}: the session goes on (still in manual mode)");
    g.rollback().unwrap();
    g.set_autocommit(true).unwrap();
    drop(g);

    // The pool: no new login for the next session of the same settings, unless the closed one had state.
    let key = format!("engine-test-informix-{via}");
    let mut a = guarded(DbKind::Informix, connect, &key, "celer");
    let sid_a = scalar(&mut a, SID);
    drop(a);
    let t0 = Instant::now();
    let mut b = guarded(DbKind::Informix, connect, &key, "celer");
    eprintln!("{via}: sesión nueva con la conexión libre de otra: {} ms", t0.elapsed().as_millis());
    assert!(b.reused, "{via}: la conexión libre se reutiliza");
    assert_eq!(scalar(&mut b, SID), sid_a, "{via}: misma sesión del servidor");
    b.set_autocommit(false).unwrap();
    drop(b);
    let c = guarded(DbKind::Informix, connect, &key, "celer");
    assert!(!c.reused, "{via}: una sesión en modo manual no deja su conexión");
    drop(c);
    crate::guard::pool_forget(&format!("engine-test-{key}"));
}

#[test]
fn informix_reconnects() {
    let Some((cfg, lib)) = informix_cfg() else { return };
    let mut admin_cfg = cfg.clone();
    admin_cfg.database = "sysadmin".into();
    let mut admin = crate::odbc_driver::OdbcDriver::connect(admin_cfg, lib.clone()).expect("conexión a sysadmin");
    let connect: Connector = std::sync::Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::odbc_driver::OdbcDriver::connect(cfg.clone(), lib.clone())?) as Box<dyn Driver>) });
    informix_reconnect_suite("DRDA", &connect, &mut admin);
}

#[test]
fn informix_jdbc_reconnects() {
    let Some((cfg, rt)) = informix_jdbc_cfg() else { return };
    let mut admin_cfg = cfg.clone();
    admin_cfg.database = "sysadmin".into();
    let mut admin = crate::jdbc::connect(admin_cfg, rt.clone()).expect("conexión a sysadmin por JDBC");
    let connect: Connector = std::sync::Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::jdbc::connect(cfg.clone(), rt.clone())?) as Box<dyn Driver>) });
    informix_reconnect_suite("JDBC", &connect, &mut admin);
}

// ───────────────────────────────────────────────────────────────── the library on every engine

/// What the interface sends when one library script runs on a connection of `kind` («Ejecutar en…»), from
/// dev/library-sql.ts: the same saved entry everywhere, with its declared parameter (and, from the variables
/// feature on, its variables) resolved the way the console does it.
fn library_statements(input: serde_json::Value) -> Vec<Statement> {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../dev/library-sql.ts");
    let node = std::env::var("CELER_NODE").unwrap_or_else(|_| "node".into());
    let mut child = Command::new(node)
        .args(["--experimental-strip-types", "--no-warnings", script])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("node (CELER_NODE) para dev/library-sql.ts");
    child.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "library-sql.ts: {}", String::from_utf8_lossy(&out.stderr));
    serde_json::from_slice(&out.stdout).unwrap()
}

/// celer_lib_check (ids 1 to 3) in `schema` (or the session's default one), the library's statements, and clean up.
fn library_suite(d: &mut dyn Driver, kind: &str, schema: Option<&str>) {
    let table = match schema {
        Some(s) => format!("{s}.celer_lib_check"),
        None => "celer_lib_check".to_string(),
    };
    if let Some(s) = schema {
        d.execute(&format!("CREATE SCHEMA IF NOT EXISTS {s}"), 10).unwrap();
    }
    d.execute(&format!("DROP TABLE IF EXISTS {table}"), 10).unwrap();
    d.execute(&format!("CREATE TABLE {table} (id INT NOT NULL PRIMARY KEY, nombre VARCHAR(40) NOT NULL)"), 10).unwrap();
    // One row per INSERT: Informix has no multi-row VALUES.
    for (id, name) in [(1, "uno"), (2, "dos"), (3, "tres")] {
        d.execute(&format!("INSERT INTO {table} (id, nombre) VALUES ({id}, '{name}')"), 10).unwrap();
    }
    let statements = library_statements(json!({ "kind": kind, "schema": schema, "table": table }));
    run_generated(d, &statements);
    // The MCP tools substitute ${variables} in the core (variables.rs): the same query, on the same engine.
    let kind_of = match kind {
        "postgres" => DbKind::Postgres,
        "mysql" => DbKind::Mysql,
        "mssql" => DbKind::Mssql,
        "sqlite" => DbKind::Sqlite,
        "informix" => DbKind::Informix,
        _ => DbKind::Odbc,
    };
    let vars: std::collections::HashMap<String, crate::variables::Var> = [
        ("tabla".to_string(), crate::variables::Var { value: table.clone(), raw: true }),
        ("desde".to_string(), crate::variables::Var { value: "2".into(), raw: false }),
    ]
    .into_iter()
    .collect();
    let sql = crate::variables::substitute("SELECT id, nombre FROM ${tabla} WHERE id >= ${desde} AND nombre <> '${desde}' ORDER BY id", kind_of, &vars);
    let (_, rows) = all_rows(d, &sql);
    assert_eq!(rows.len(), 2, "{sql}");
    println!("✓ MCP variables (core)");
    d.execute(&format!("DROP TABLE {table}"), 10).unwrap();
}

#[test]
fn library_postgres() {
    let Some(s) = spec("CELER_PG_TEST") else { return };
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Postgres;
    cfg.encryption = "off".into();
    cfg.host = get(&s, "host");
    cfg.port = get(&s, "port").parse().ok();
    cfg.user = get(&s, "user");
    cfg.password = Some(get(&s, "password"));
    cfg.database = get(&s, "dbname");
    let mut d = crate::postgres::PostgresDriver::connect(cfg).expect("conexión PostgreSQL");
    // In a schema outside search_path: only the target's schema (SET search_path) makes the script find it.
    library_suite(&mut d, "postgres", Some("celer_lib"));
    d.execute("DROP SCHEMA celer_lib", 10).unwrap();
}

/// MySQL, and MariaDB in the second run of dev/wsl/engines.sh (it runs the tests named "mysql").
#[test]
fn library_mysql() {
    let Ok(url) = std::env::var("CELER_MYSQL_TEST") else { return };
    let rest = url.trim().trim_start_matches("mysql://");
    let (auth, hostdb) = rest.rsplit_once('@').expect("mysql://user:pass@host:port/db");
    let (user, pass) = auth.split_once(':').unwrap_or((auth, ""));
    let (hostport, db) = hostdb.split_once('/').unwrap_or((hostdb, ""));
    let (host, port) = hostport.split_once(':').unwrap_or((hostport, "3306"));
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Mysql;
    cfg.host = host.into();
    cfg.port = port.parse().ok();
    cfg.user = user.into();
    cfg.password = Some(pass.into());
    cfg.database = db.into();
    cfg.encryption = "login".into();
    let mut d = crate::mysql::MysqlDriver::connect(cfg).expect("conexión MySQL / MariaDB");
    println!("{}", d.server_info().unwrap_or_default());
    library_suite(&mut d, "mysql", None);
}

#[test]
fn library_sqlite() {
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Sqlite;
    cfg.id = "library-sqlite-test".into();
    cfg.file_path = ":memory:".into();
    let mut d = crate::sqlite::SqliteDriver::connect(cfg).expect("SQLite en memoria");
    library_suite(&mut d, "sqlite", None);
}

#[test]
fn library_mssql() {
    let Some(mut master) = mssql("master") else { return };
    master.execute("IF DB_ID('celer_test') IS NULL CREATE DATABASE celer_test", 10).unwrap();
    drop(master);
    let mut d = mssql("celer_test").unwrap();
    library_suite(&mut d, "mssql", None);
}

#[test]
fn library_informix() {
    let Some((cfg, lib)) = informix_cfg() else { return };
    let mut d = drda_connect(lib)(cfg).expect("conexión Informix por DRDA");
    library_suite(d.as_mut(), "informix", None);
}

/// Generic ODBC: CELER_ODBC_TEST is a connection string to any source (e.g. the PostgreSQL ODBC driver to the test
/// server: "Driver={PostgreSQL Unicode};Server=localhost;Port=15432;Database=celer;Uid=celer;Pwd=celer;").
#[test]
fn library_odbc() {
    let Ok(conn_str) = std::env::var("CELER_ODBC_TEST") else { return };
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Odbc;
    cfg.odbc_conn_str = conn_str;
    let mut d = crate::odbc_driver::OdbcDriver::connect(cfg, crate::odbc::system_manager().to_string()).expect("conexión ODBC");
    library_suite(&mut d, "odbc", None);
}

#[test]
fn library_informix_jdbc() {
    let Some((cfg, rt)) = informix_jdbc_cfg() else { return };
    let mut d = jdbc_connect(rt)(cfg).expect("conexión Informix por JDBC");
    library_suite(d.as_mut(), "informix", None);
}

// ───────────────────────────────────────────────────────────────── «Exportar selección» with long binaries (#230)

/// A binary value over the grid's 4 KB preview: the grid holds it cut with "…", «Exportar selección» refuses it
/// instead of writing the cut text, and the export of the query writes it whole. `create` makes celer_grid_bin
/// (id, v) and `insert` puts row 1 in it, of `bytes` bytes when the test knows how many (at least 64 KB otherwise).
/// `whole`: false skips the check of the query's export, for a driver that cannot read whole values yet.
fn grid_binary_suite(d: &mut dyn Driver, engine: DbKind, create: &str, insert: &str, bytes: Option<usize>, whole: bool) {
    let _ = d.execute("DROP TABLE celer_grid_bin", 10);
    d.execute(create, 10).unwrap();
    d.execute(insert, 10).unwrap();
    let (cols, rows) = all_rows(d, "SELECT id, v FROM celer_grid_bin");
    println!("{engine:?} grid: {:?} {}…", cols[1].kind, &txt(&rows[0][1])[..12]);
    assert!(matches!(&rows[0][1], Cell::Text(s) if s.starts_with("0x") && s.ends_with('…')), "the grid's preview is cut");
    let dir = std::env::temp_dir();
    let quoted = vec![d.quote_ident("id"), d.quote_ident("v")];
    for format in ["sql", "csv", "json"] {
        let path = dir.join(format!("celer-grid-bin-{engine:?}-{}.{format}", std::process::id())).to_string_lossy().into_owned();
        let o = crate::export::ExportOptions { format: format.into(), path: path.clone(), ..Default::default() };
        let e = crate::export::export_grid(cols.clone(), &rows, &quoted, &o, engine).unwrap_err().to_string();
        assert!(e.contains("binarios recortados"), "{format}: {e}");
        assert!(!std::path::Path::new(&path).exists(), "{format}: nothing written");
    }
    // The export of the query has the whole value.
    let path = dir.join(format!("celer-grid-bin-{engine:?}-{}.csv", std::process::id())).to_string_lossy().into_owned();
    let o = crate::export::ExportOptions { path: path.clone(), header: false, bom: false, ..Default::default() };
    crate::export::export(d, "SELECT v FROM celer_grid_bin", &o, engine, &|_| {}, &|| false).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let chars = text.trim_end().len();
    match bytes {
        _ if !whole => println!("NOT TESTED: {engine:?} exports binaries cut to {chars} chars"),
        Some(n) => assert_eq!(chars, 2 + 2 * n, "whole value"),
        None => assert!(chars > 2 + 2 * 65536 && !text.contains('…'), "whole value: {chars} chars"),
    }
    d.execute("DROP TABLE celer_grid_bin", 10).unwrap();
    println!("✓ {engine:?}: «Exportar selección» refuses a cut binary; the query's export has {chars} chars");
}

#[test]
fn grid_binary_postgres() {
    let Some(s) = spec("CELER_PG_TEST") else { return };
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Postgres;
    cfg.encryption = "off".into();
    cfg.host = get(&s, "host");
    cfg.port = get(&s, "port").parse().ok();
    cfg.user = get(&s, "user");
    cfg.password = Some(get(&s, "password"));
    cfg.database = get(&s, "dbname");
    let mut d = crate::postgres::PostgresDriver::connect(cfg).expect("conexión PostgreSQL");
    grid_binary_suite(&mut d, DbKind::Postgres, "CREATE TABLE celer_grid_bin (id INT, v BYTEA)", "INSERT INTO celer_grid_bin VALUES (1, decode(repeat('ab', 5000), 'hex'))", Some(5000), true);
}

/// MySQL, and MariaDB in the second run of dev/wsl/engines.sh.
#[test]
fn grid_binary_mysql() {
    let Ok(url) = std::env::var("CELER_MYSQL_TEST") else { return };
    let rest = url.trim().trim_start_matches("mysql://");
    let (auth, hostdb) = rest.rsplit_once('@').expect("mysql://user:pass@host:port/db");
    let (user, pass) = auth.split_once(':').unwrap_or((auth, ""));
    let (hostport, db) = hostdb.split_once('/').unwrap_or((hostdb, ""));
    let (host, port) = hostport.split_once(':').unwrap_or((hostport, "3306"));
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Mysql;
    cfg.host = host.into();
    cfg.port = port.parse().ok();
    cfg.user = user.into();
    cfg.password = Some(pass.into());
    cfg.database = db.into();
    cfg.encryption = "login".into();
    let mut d = crate::mysql::MysqlDriver::connect(cfg).expect("conexión MySQL / MariaDB");
    println!("{}", d.server_info().unwrap_or_default());
    grid_binary_suite(&mut d, DbKind::Mysql, "CREATE TABLE celer_grid_bin (id INT, v BLOB)", "INSERT INTO celer_grid_bin VALUES (1, UNHEX(REPEAT('AB', 5000)))", Some(5000), true);
}

#[test]
fn grid_binary_sqlite() {
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Sqlite;
    cfg.file_path = ":memory:".into();
    let mut d = crate::sqlite::SqliteDriver::connect(cfg).expect("SQLite en memoria");
    grid_binary_suite(&mut d, DbKind::Sqlite, "CREATE TABLE celer_grid_bin (id INT, v BLOB)", "INSERT INTO celer_grid_bin VALUES (1, randomblob(5000))", Some(5000), true);
}

#[test]
fn grid_binary_mssql() {
    let Some(mut master) = mssql("master") else { return };
    master.execute("IF DB_ID('celer_test') IS NULL CREATE DATABASE celer_test", 10).unwrap();
    drop(master);
    let mut d = mssql("celer_test").unwrap();
    grid_binary_suite(&mut d, DbKind::Mssql, "CREATE TABLE celer_grid_bin (id INT, v VARBINARY(MAX))", "INSERT INTO celer_grid_bin VALUES (1, CONVERT(VARBINARY(MAX), REPLICATE(CAST('x' AS VARCHAR(MAX)), 5000)))", Some(5000), true);
}

/// Informix has no binary literal: the value is a file of the server's (/etc/services, hundreds of KB, so an ODBC
/// read takes several pieces) read into a smart large object.
const IFX_GRID_BIN: (&str, &str) = (
    "CREATE TABLE celer_grid_bin (id INT, v BLOB)",
    "INSERT INTO celer_grid_bin VALUES (1, FILETOBLOB('/etc/services', 'server'))",
);

/// A BLOB needs an sbspace, which a fresh Informix container lacks (onspaces -c -S sbspace … adds one).
fn ifx_has_sbspace(d: &mut dyn Driver) -> bool {
    let has = scalar(d, "SELECT COUNT(*) FROM sysmaster:sysdbspaces WHERE is_sbspace = 1") != "0";
    if !has {
        println!("NOT TESTED: the server has no sbspace for a BLOB");
    }
    has
}

#[test]
fn grid_binary_informix() {
    let Some((cfg, lib)) = informix_cfg() else { return };
    let mut d = drda_connect(lib)(cfg).expect("conexión Informix por DRDA");
    if ifx_has_sbspace(d.as_mut()) {
        // IBM's CLI hands a BLOB over as hex text without 0x (kind Other), not as a binary: nothing to refuse.
        let _ = d.execute("DROP TABLE celer_grid_bin", 10);
        d.execute(IFX_GRID_BIN.0, 10).unwrap();
        d.execute(IFX_GRID_BIN.1, 10).unwrap();
        let (cols, rows) = all_rows(d.as_mut(), "SELECT id, v FROM celer_grid_bin");
        println!("NOT TESTED: DRDA reads a BLOB as {:?} text {}…", cols[1].kind, &txt(&rows[0][1])[..12]);
        d.execute("DROP TABLE celer_grid_bin", 10).unwrap();
    }
}

#[test]
fn grid_binary_informix_jdbc() {
    let Some((cfg, rt)) = informix_jdbc_cfg() else { return };
    let mut d = jdbc_connect(rt)(cfg).expect("conexión Informix por JDBC");
    if ifx_has_sbspace(d.as_mut()) {
        // The bridge sends the grid's preview (BINARY_LIMIT in CelerBridge.java), also to an export.
        grid_binary_suite(d.as_mut(), DbKind::Informix, IFX_GRID_BIN.0, IFX_GRID_BIN.1, None, false);
    }
}

/// Generic ODBC (psqlODBC to the PostgreSQL test server in engines.sh).
#[test]
fn grid_binary_odbc() {
    let Ok(conn_str) = std::env::var("CELER_ODBC_TEST") else { return };
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Odbc;
    cfg.odbc_conn_str = conn_str;
    let mut d = crate::odbc_driver::OdbcDriver::connect(cfg, crate::odbc::system_manager().to_string()).expect("conexión ODBC");
    grid_binary_suite(&mut d, DbKind::Odbc, "CREATE TABLE celer_grid_bin (id INT, v BYTEA)", "INSERT INTO celer_grid_bin VALUES (1, decode(repeat('ab', 5000), 'hex'))", Some(5000), true);
}

// ───────────────────────────────────────────────────────────────── migration assistant (#102)

/// A data folder of its own (its known_hosts starts empty) with the Informix drivers of the environment in its
/// settings, as the app keeps them: what `lib.rs prepare` reads.
fn sample_store(name: &str) -> crate::store::Store {
    // The IBM CLI reads one db2dsdriver.cfg per process: the suite's (as informix_cfg), not this throwaway folder's.
    crate::drivers::use_cli_cfg_dir(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/target/celer-engine-tests")));
    let dir = std::env::temp_dir().join(format!("celer-sample-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let jar = std::env::var_os("CELER_JDBC_JARS").and_then(|j| std::env::split_paths(&j).next()).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let settings = json!({
        "ibmDriverPath": std::env::var("CELER_IBM_LIB").unwrap_or_default(),
        "javaPath": std::env::var("CELER_JAVA").unwrap_or_default(),
        "informixJdbcPath": jar,
    });
    std::fs::write(dir.join("settings.json"), settings.to_string()).unwrap();
    crate::store::Store::new(dir)
}

/// The migration samples (dev/fixtures/migrate) name the engines of dev/wsl/compose.yml by their ports there; they
/// only connect where that environment is the one under test (CELER_PG_TEST on its port 15432, as engines.sh sets
/// it), not against the local servers of dev/testdb-*.ps1.
fn compose_engines() -> bool {
    spec("CELER_PG_TEST").is_some_and(|s| get(&s, "port") == "15432")
}

/// The connections the migration assistant makes of the DBeaver and DbVisualizer samples (dev/fixtures/migrate, one
/// per engine of dev/wsl/compose.yml, printed by dev/migrate-sample.ts) open as imported, through lib.rs `prepare`,
/// and answer a query. ODBC needs the DSN CelerPG (a PostgreSQL ODBC data source); without it, it is skipped.
#[test]
fn migrated_connections_connect() {
    if !compose_engines() {
        return;
    }
    let node = std::env::var("CELER_NODE").unwrap_or_else(|_| "node".into());
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../dev/migrate-sample.ts");
    let out = Command::new(node).args(["--experimental-strip-types", "--no-warnings", script]).output().expect("node (CELER_NODE) para dev/migrate-sample.ts");
    assert!(out.status.success(), "migrate-sample.ts: {}", String::from_utf8_lossy(&out.stderr));
    let imported: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(imported.len(), 19, "9 de DBeaver y 10 de DbVisualizer");
    let store = sample_store("imported");
    let odbc_dsn = Command::new("odbcinst").args(["-q", "-s"]).output().map(|o| String::from_utf8_lossy(&o.stdout).contains("[CelerPG]")).unwrap_or(false);
    let mut failures = Vec::new();
    for item in imported {
        let tool = item["tool"].as_str().unwrap_or("").to_string();
        let mut cfg: ConnConfig = serde_json::from_value(item).expect("ConnConfig");
        let label = format!("{tool} «{}»", cfg.name);
        if cfg.kind == DbKind::Odbc && !odbc_dsn {
            eprintln!("⚠ {label}: sin el DSN CelerPG en este equipo");
            continue;
        }
        if cfg.kind == DbKind::Informix && cfg.informix_mode == "drda" && std::env::var("CELER_IBM_LIB").is_err() {
            eprintln!("⚠ {label}: sin el driver IBM CLI (CELER_IBM_LIB)");
            continue;
        }
        if cfg.ssh.enabled && spec("CELER_SSH_TEST").is_none() {
            eprintln!("⚠ {label}: sin el bastión SSH de prueba (CELER_SSH_TEST)");
            continue;
        }
        cfg.id = String::new();
        let probe = if cfg.kind == DbKind::Informix { "SELECT 1 FROM systables WHERE tabid = 1" } else { "SELECT 1" };
        let connect = || crate::prepare(&store, cfg.clone()).map_err(anyhow::Error::msg).and_then(|p| (p.connector)().map(|d| (d, p.route)));
        // Through SSH, each host key not seen yet is shown first; here the user trusts the test bastion's.
        let mut result = connect();
        for _ in 0..3 {
            let token = match &result {
                Err(e) if e.to_string().starts_with("SSH_HOST_UNKNOWN:") => e.to_string().split(':').nth(1).unwrap_or("").to_string(),
                _ => break,
            };
            crate::ssh::trust(&store.dir, &token).expect("confiar en la clave");
            result = connect();
        }
        match result {
            Ok((mut d, route)) => match d.execute(probe, 10) {
                Ok(out) => {
                    assert_eq!(txt(&out.results[0].rows[0][0]), "1", "{label}");
                    eprintln!("✔ {label}: {} {}", d.server_info().unwrap_or_default(), route);
                }
                Err(e) => failures.push(format!("{label}: {e}")),
            },
            Err(e) => failures.push(format!("{label}: {e}")),
        }
    }
    let _ = std::fs::remove_dir_all(&store.dir);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ───────────────────────────────────────────────────────────────── export with passwords (#101)

/// Export «con contraseñas» → import elsewhere, on every engine: the connections of the migration samples (one per
/// engine, two through the SSH bastion) with their passwords kept as the credential store keeps them; their secrets
/// collected and sealed with a passphrase as `export_secrets` does, opened as `open_secrets` does (a wrong passphrase
/// opens nothing), and given back to the connections as the interface does on import; each one then connects from a
/// fresh data folder without any password typed.
#[test]
fn migrated_passwords_connect_after_export_and_import() {
    if !compose_engines() {
        return;
    }
    let node = std::env::var("CELER_NODE").unwrap_or_else(|_| "node".into());
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../dev/migrate-sample.ts");
    let out = Command::new(node).args(["--experimental-strip-types", "--no-warnings", script]).output().expect("node (CELER_NODE) para dev/migrate-sample.ts");
    assert!(out.status.success(), "migrate-sample.ts: {}", String::from_utf8_lossy(&out.stderr));
    let samples: Vec<serde_json::Value> = serde_json::from_slice(&out.stdout).unwrap();
    // The source machine: connections saved without secrets, the secrets in its credential store.
    let mut keyring = std::collections::HashMap::new();
    let mut conns = Vec::new();
    for (i, item) in samples.into_iter().filter(|i| i["tool"] == "dbeaver").enumerate() {
        let mut cfg: ConnConfig = serde_json::from_value(item).unwrap();
        cfg.id = format!("src-{i}");
        if let Some(p) = cfg.password.take().filter(|p| !p.is_empty()) {
            keyring.insert(cfg.id.clone(), p);
        }
        for account in crate::model::SshConfig::ACCOUNTS {
            if let Some(v) = cfg.ssh.secret_mut(account).take() {
                keyring.insert(crate::model::ssh_account(&cfg.id, account), v);
            }
        }
        conns.push(cfg);
    }
    let requests = conns.iter().map(|c| (c.id.clone(), None)).collect();
    let sets = crate::secrets::collect(&conns, requests, |account| keyring.get(account).cloned());
    let block = crate::secrets::seal(&sets, Some("una frase de exportación")).unwrap();
    let text = block.to_string();
    assert!(keyring.values().all(|secret| !text.contains(secret.as_str())), "no secret in clear");
    assert!(crate::secrets::open(&block, Some("otra")).unwrap_err().to_string().starts_with("SECRETS_PASSPHRASE:"));
    let opened = crate::secrets::open(&block, Some("una frase de exportación")).unwrap();

    // The other machine: a fresh data folder; each connection gets its secrets from the file, none typed.
    let fresh = sample_store("fresh-import");
    let odbc_dsn = Command::new("odbcinst").args(["-q", "-s"]).output().map(|o| String::from_utf8_lossy(&o.stdout).contains("[CelerPG]")).unwrap_or(false);
    let mut failures = Vec::new();
    for (index, mut cfg) in conns.into_iter().enumerate() {
        let label = format!("«{}»", cfg.name);
        if (cfg.kind == DbKind::Odbc && !odbc_dsn) || (cfg.ssh.enabled && spec("CELER_SSH_TEST").is_none()) || (cfg.informix_mode == "drda" && std::env::var("CELER_IBM_LIB").is_err()) {
            eprintln!("⚠ {label}: no disponible en este equipo");
            continue;
        }
        let set = opened.get(&index.to_string()).cloned().unwrap_or_default();
        assert!(cfg.kind == DbKind::Sqlite || set.password.is_some(), "{label}: su contraseña viaja en el fichero");
        cfg.id = String::new();
        cfg.password = set.password.clone();
        cfg.ssh.password = set.ssh_password.clone();
        cfg.ssh.passphrase = set.ssh_passphrase.clone();
        cfg.ssh.private_key = set.ssh_key.clone();
        let probe = if cfg.kind == DbKind::Informix { "SELECT 1 FROM systables WHERE tabid = 1" } else { "SELECT 1" };
        let connect = || crate::prepare(&fresh, cfg.clone()).map_err(anyhow::Error::msg).and_then(|p| (p.connector)());
        let mut result = connect();
        // A new machine has not seen the bastion's key: shown and trusted once, as in the app.
        while let Err(e) = &result {
            let text = e.to_string();
            let Some(token) = text.strip_prefix("SSH_HOST_UNKNOWN:").and_then(|t| t.split(':').next()) else { break };
            crate::ssh::trust(&fresh.dir, token).unwrap();
            result = connect();
        }
        match result.and_then(|mut d| d.execute(probe, 10)) {
            Ok(out) => {
                assert_eq!(txt(&out.results[0].rows[0][0]), "1", "{label}");
                eprintln!("✔ {label}: conecta tras importar, sin escribir contraseñas");
            }
            Err(e) => failures.push(format!("{label}: {e}")),
        }
    }
    let _ = std::fs::remove_dir_all(&fresh.dir);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ───────────────────────────────────────────────────────────────── SSH tunnels (ssh.rs)
//   CELER_SSH_TEST="host=localhost port=2222 user=celer password=celer key=<private key> container=celer-sshd
//                   pg=celer-pg:5432 mysql=celer-mysql:3306 mariadb=celer-mariadb:3306 mssql=celer-mssql:1433 ifx=celer-ifx"
// The engine addresses only resolve inside the Docker network of dev/wsl/compose.yml: the tunnel is the only route.

/// One engine reached through the bastion: its settings with the target as the bastion sees it.
struct Tunnelled {
    name: &'static str,
    cfg: ConnConfig,
    probe: &'static str,
}

fn ssh_spec() -> Option<Vec<(String, String)>> {
    spec("CELER_SSH_TEST")
}

fn split_target(text: &str, default_port: u16) -> (String, Option<u16>) {
    match text.split_once(':') {
        Some((host, port)) => (host.into(), port.parse().ok()),
        None => (text.into(), Some(default_port)),
    }
}

/// Every engine of the environment, through the tunnel, authenticated with the test key.
fn tunnelled_engines(s: &[(String, String)]) -> Vec<Tunnelled> {
    let ssh = crate::model::SshConfig {
        enabled: true,
        host: get(s, "host"),
        port: get(s, "port").parse().ok(),
        user: get(s, "user"),
        auth: "key".into(),
        key_path: get(s, "key"),
        ..Default::default()
    };
    let mut out = Vec::new();
    let mut add = |name: &'static str, mut cfg: ConnConfig, target: &str, port: u16, probe: &'static str| {
        let (host, p) = split_target(target, port);
        cfg.id = format!("ssh-test-{name}");
        cfg.host = host;
        cfg.port = p;
        cfg.ssh = ssh.clone();
        out.push(Tunnelled { name, cfg, probe });
    };
    if let Some(pg) = spec("CELER_PG_TEST") {
        let cfg = ConnConfig { kind: DbKind::Postgres, user: get(&pg, "user"), password: Some(get(&pg, "password")), database: get(&pg, "dbname"), encryption: "off".into(), ..Default::default() };
        add("PostgreSQL", cfg, &get(s, "pg"), 5432, "SELECT 1");
    }
    if let Some(url) = std::env::var("CELER_MYSQL_TEST").ok().and_then(|u| u.strip_prefix("mysql://").map(str::to_string)) {
        let (auth, rest) = url.rsplit_once('@').unwrap_or(("", ""));
        let (user, password) = auth.split_once(':').unwrap_or((auth, ""));
        let database = rest.split_once('/').map(|(_, d)| d).unwrap_or("");
        let cfg = ConnConfig { kind: DbKind::Mysql, user: user.into(), password: Some(password.into()), database: database.into(), encryption: "login".into(), ..Default::default() };
        add("MySQL", cfg.clone(), &get(s, "mysql"), 3306, "SELECT 1");
        add("MariaDB", cfg, &get(s, "mariadb"), 3306, "SELECT 1");
    }
    if let Some(cfg) = mssql_cfg("master") {
        add("SQL Server", cfg, &get(s, "mssql"), 1433, "SELECT 1");
    }
    if let Some((mut cfg, _)) = informix_cfg() {
        cfg.informix_mode = "drda".into();
        add("Informix DRDA", cfg, &format!("{}:9089", get(s, "ifx")), 9089, "SELECT 1 FROM systables WHERE tabid = 1");
    }
    if let Some((cfg, _)) = informix_jdbc_cfg() {
        add("Informix JDBC", cfg, &format!("{}:9088", get(s, "ifx")), 9088, "SELECT 1 FROM systables WHERE tabid = 1");
    }
    if mongo_cfg().is_some() && !get(s, "mongo").is_empty() {
        // Through the tunnel the connection names host and port (a URI's hosts are not the bastion's view).
        let cfg = ConnConfig { kind: DbKind::Mongo, user: "celer".into(), password: Some("celer".into()), database: "celer".into(), encryption: "disable".into(), ..Default::default() };
        add("MongoDB", cfg, &get(s, "mongo"), 27017, "db.runCommand({ ping: 1 })");
    }
    out.retain(|t| !t.cfg.host.is_empty());
    out
}

/// The connector the app would use (lib.rs `prepare`).
fn ssh_prepared(store: &crate::store::Store, cfg: &ConnConfig) -> crate::Prepared {
    crate::prepare(store, cfg.clone()).unwrap_or_else(|e| panic!("{}: {e}", cfg.name))
}

/// The bastion's host key is unknown to a new data folder: nothing connects until it is trusted. Returns whether it
/// had to be trusted (the user's own ~/.ssh/known_hosts may know it already).
fn trust_bastion(store: &crate::store::Store, cfg: &ConnConfig) -> bool {
    let prepared = ssh_prepared(store, cfg);
    match (prepared.connector)() {
        Ok(_) => false,
        Err(e) => {
            let text = e.to_string();
            assert!(text.starts_with("SSH_HOST_UNKNOWN:"), "la primera vez, la clave es desconocida: {text}");
            let token = text.split(':').nth(1).unwrap().to_string();
            let info = crate::ssh::pending_info(&token).expect("clave pendiente");
            assert!(info.fingerprint.starts_with("SHA256:"), "{info:?}");
            assert!(text.contains(&info.fingerprint), "the error shows the fingerprint: {text}");
            crate::ssh::trust(&store.dir, &token).expect("confiar en la clave");
            true
        }
    }
}

/// Every network engine through the bastion: the host key is not accepted until trusted, each engine connects only
/// through the tunnel (its address does not resolve outside Docker), the sessions of a connection share one tunnel,
/// «Probar conexión» reports the SSH steps apart, and a restarted bastion is crossed again on the next query.
#[test]
fn ssh_tunnel_every_engine() {
    let Some(s) = ssh_spec() else { return };
    let engines = tunnelled_engines(&s);
    assert!(!engines.is_empty(), "CELER_SSH_TEST sin motores de prueba");
    let store = sample_store("engines");
    let trusted = trust_bastion(&store, &engines[0].cfg);
    eprintln!("SSH: clave del bastión {}", if trusted { "confirmada por el usuario" } else { "ya conocida en ~/.ssh/known_hosts" });

    let mut sessions = Vec::new();
    for t in &engines {
        // Not reachable without the tunnel.
        let host = t.cfg.host.clone();
        assert!(std::net::ToSocketAddrs::to_socket_addrs(&(host.as_str(), 1)).is_err(), "{}: {host} no debe resolverse fuera de Docker", t.name);

        // «Probar conexión»: SSH, forward, login and database, each apart.
        let prepared = ssh_prepared(&store, &t.cfg);
        assert!(prepared.route.contains("túnel SSH"), "{}: {}", t.name, prepared.route);
        let report = crate::probe::run(&t.cfg, prepared.connector.clone(), &prepared.route, prepared.ssh.as_deref());
        let steps: Vec<(&str, &str)> = report.steps.iter().map(|s| (s.id, s.status)).collect();
        assert!(report.ok, "{}: {steps:?} {}", t.name, report.error);
        assert_eq!(steps, [("ssh", "ok"), ("forward", "ok"), ("login", "ok"), ("database", "ok")], "{}", t.name);

        // Two sessions of the connection, one tunnel.
        let key = if t.cfg.kind == DbKind::Mssql { String::new() } else { prepared.key.clone() };
        let mut a = guarded(t.cfg.kind, &prepared.connector, &key, "");
        let mut b = guarded(t.cfg.kind, &prepared.connector, &key, "");
        assert_eq!(scalar(&mut a, t.probe), "1", "{}", t.name);
        assert_eq!(scalar(&mut b, t.probe), "1", "{}", t.name);
        let plan = prepared.ssh.clone().unwrap();
        let port = plan.tunnel().unwrap().local_port;
        assert_eq!(plan.tunnel().unwrap().local_port, port, "{}: un túnel por conexión", t.name);
        eprintln!("SSH ✔ {}: por el túnel (puerto local {port}) · {}", t.name, report.steps[0].detail);
        sessions.push((t, a, b, key));
    }

    // The bastion restarts: every tunnel drops; the next query brings tunnel and session back (reads are repeated).
    let container = get(&s, "container");
    if !container.is_empty() {
        let restarted = Command::new("docker").args(["restart", &container]).output().expect("docker restart");
        assert!(restarted.status.success(), "{}", String::from_utf8_lossy(&restarted.stderr));
        std::thread::sleep(Duration::from_millis(1500));
        for (t, a, _, _) in &mut sessions {
            let t0 = Instant::now();
            let out = a.execute(t.probe, 10).unwrap_or_else(|e| panic!("{} tras reiniciar el bastión: {e}", t.name));
            eprintln!("SSH ✔ {}: túnel y sesión recuperados en {} ms {:?}", t.name, t0.elapsed().as_millis(), out.messages);
            assert_eq!(txt(&out.results[0].rows[0][0]), "1", "{}", t.name);
        }
    }
    for (_, a, b, key) in sessions {
        drop(a);
        drop(b);
        crate::guard::pool_forget(&format!("engine-test-{key}"));
    }
    let _ = std::fs::remove_dir_all(&store.dir);
}

/// «Historial de la fila» on an Informix JDBC connection through SSH (#180): the read goes through the connection's
/// tunnel, as its sessions do, instead of straight to a host only the bastion reaches. Asked without turning full row
/// logging on, it changes nothing on the server.
#[test]
fn ssh_tunnel_row_history() {
    use crate::rowhistory::{KeyPart, Request};
    let Some(s) = ssh_spec() else { return };
    let Some(t) = tunnelled_engines(&s).into_iter().find(|t| t.name == "Informix JDBC") else { return };
    let Some((direct, rt)) = informix_jdbc_cfg() else { return };
    let mut d = jdbc_connect(rt.clone())(direct.clone()).expect("conexión Informix por JDBC");
    for sql in ["DROP TABLE IF EXISTS rh_ssh", "CREATE TABLE rh_ssh (id INT PRIMARY KEY, n INT)", "INSERT INTO rh_ssh VALUES (1, 10)"] {
        d.execute(sql, 10).unwrap_or_else(|e| panic!("{sql}\n→ {e}"));
    }
    let store = sample_store("rowhistory");
    trust_bastion(&store, &t.cfg);
    let request = || Request {
        database: direct.database.clone(),
        owner: String::new(),
        table: "rh_ssh".into(),
        key: vec![KeyPart { column: "id".into(), value: "1".into() }],
        enable_full_row_logging: false,
    };
    let stop = std::sync::atomic::AtomicBool::new(false);
    // Straight to the host behind the bastion: it does not resolve here.
    let straight = crate::rowhistory::read_via(t.cfg.clone(), None, rt.clone(), request(), &stop, None);
    assert!(straight.is_err(), "{}: sin el túnel no se llega: {:?}", t.name, straight.map(|h| h.status));
    let plan = crate::ssh::Plan::new(&t.cfg, &store.dir).unwrap();
    let h = crate::rowhistory::read_via(t.cfg.clone(), Some(&plan), rt, request(), &stop, None).unwrap_or_else(|e| panic!("{}: por el túnel: {e}", t.name));
    assert!(h.status == "needsFullRowLogging" || h.reason.contains("syscdcv1"), "{h:?}");
    println!("✓ {}: historial de la fila por el túnel SSH ({})", t.name, h.status);
    d.execute("DROP TABLE IF EXISTS rh_ssh", 10).ok();
    let _ = std::fs::remove_dir_all(&store.dir);
}

/// «Historial de la fila» runs the connection's startup script on the connection it opens, as every session does
/// (#180): a broken script fails the read and says so, a good one lets it through.
#[test]
fn row_history_runs_startup_script() {
    use crate::rowhistory::{KeyPart, Request};
    let Some((cfg, rt)) = informix_jdbc_cfg() else { return };
    let mut d = jdbc_connect(rt.clone())(cfg.clone()).expect("conexión Informix por JDBC");
    for sql in ["DROP TABLE IF EXISTS rh_startup", "CREATE TABLE rh_startup (id INT PRIMARY KEY, n INT)", "INSERT INTO rh_startup VALUES (1, 10)"] {
        d.execute(sql, 10).unwrap_or_else(|e| panic!("{sql}\n→ {e}"));
    }
    let request = || Request {
        database: cfg.database.clone(),
        owner: String::new(),
        table: "rh_startup".into(),
        key: vec![KeyPart { column: "id".into(), value: "1".into() }],
        enable_full_row_logging: false,
    };
    let stop = std::sync::atomic::AtomicBool::new(false);
    let mut broken = cfg.clone();
    broken.startup_sql = "SELEC 1".into();
    let err = crate::rowhistory::read(broken, rt.clone(), request(), &stop, None).err().expect("script erróneo").to_string();
    assert!(err.contains("script de inicio"), "{err}");
    let mut good = cfg.clone();
    good.startup_sql = "SET LOCK MODE TO WAIT 5".into();
    let h = crate::rowhistory::read(good, rt, request(), &stop, None).unwrap_or_else(|e| panic!("con script de inicio: {e}"));
    assert!(h.status == "needsFullRowLogging" || h.reason.contains("syscdcv1"), "{h:?}");
    println!("✓ Informix JDBC: historial de la fila con el script de inicio ({})", h.status);
    d.execute("DROP TABLE IF EXISTS rh_startup", 10).ok();
}

/// Disconnecting (or deleting) a tunnelled connection closes its tunnel once its sessions have gone: the local port
/// stops listening and the bastion's login ends, instead of waiting for the janitor (#164).
#[test]
fn ssh_tunnel_closes_on_disconnect() {
    let Some(s) = ssh_spec() else { return };
    let Some(first) = tunnelled_engines(&s).into_iter().next() else { return };
    let store = sample_store("forget");
    trust_bastion(&store, &first.cfg);
    let mut cfg = first.cfg.clone();
    cfg.id = "ssh-test-forget".into();
    let prepared = ssh_prepared(&store, &cfg);
    let port = prepared.ssh.clone().unwrap().tunnel().unwrap().local_port;
    // Whether the port is taken, without connecting (a connection would go through the tunnel and keep it in use).
    let listening = || std::net::TcpListener::bind(("127.0.0.1", port)).is_err();
    let mut a = guarded(cfg.kind, &prepared.connector, &prepared.key, "");
    assert_eq!(scalar(&mut a, first.probe), "1");
    assert!(listening(), "the tunnel listens on {port}");
    // As the app disconnects: the sessions close and the connection's free ones and tunnel are forgotten at once,
    // while the forwarded connections are still ending.
    drop(a);
    crate::guard::pool_forget(&format!("engine-test-{}", prepared.key));
    crate::forget_free(&cfg.id);
    let t0 = Instant::now();
    while listening() && t0.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
    }
    eprintln!("SSH ✔ túnel cerrado al desconectar en {:?}", t0.elapsed());
    assert!(!listening(), "the tunnel still listens on {port} after disconnecting");
    // Connecting again opens a new one.
    let mut b = guarded(cfg.kind, &prepared.connector, &prepared.key, "");
    assert_eq!(scalar(&mut b, first.probe), "1");
    drop(b);
    crate::guard::pool_forget(&format!("engine-test-{}", prepared.key));
    crate::forget_free(&cfg.id);
    let _ = std::fs::remove_dir_all(&store.dir);
}

/// Password authentication, a jump host (the bastion through itself), a forward the bastion refuses and a host key
/// that changed: each says which step failed and why.
#[test]
fn ssh_tunnel_auth_jumps_and_refusals() {
    let Some(s) = ssh_spec() else { return };
    let Some(first) = tunnelled_engines(&s).into_iter().next() else { return };
    let store = sample_store("auth");
    trust_bastion(&store, &first.cfg);

    // Password, and a chain: localhost:2222 → the same sshd as seen from inside (127.0.0.1:22).
    let mut cfg = first.cfg.clone();
    cfg.id = "ssh-test-password".into();
    cfg.ssh.auth = "password".into();
    cfg.ssh.key_path.clear();
    cfg.ssh.password = Some(get(&s, "password"));
    cfg.ssh.jumps = vec![format!("{}@{}:{}", get(&s, "user"), get(&s, "host"), get(&s, "port"))];
    cfg.ssh.host = "127.0.0.1".into();
    cfg.ssh.port = Some(22);
    // The inner hop has a key of its own (127.0.0.1:22 for Celer): trusted like the first.
    let prepared = ssh_prepared(&store, &cfg);
    if let Err(e) = (prepared.connector)() {
        let text = e.to_string();
        assert!(text.starts_with("SSH_HOST_UNKNOWN:") && text.contains("127.0.0.1:22"), "{text}");
        crate::ssh::trust(&store.dir, text.split(':').nth(1).unwrap()).unwrap();
    }
    let prepared = ssh_prepared(&store, &cfg);
    let report = crate::probe::run(&cfg, prepared.connector.clone(), &prepared.route, prepared.ssh.as_deref());
    assert!(report.ok, "{:?} {}", report.steps, report.error);
    assert!(report.steps[0].detail.contains("→") && report.steps[0].detail.contains("contraseña"), "{}", report.steps[0].detail);
    eprintln!("SSH ✔ contraseña y salto: {}", report.steps[0].detail);

    // The SSH agent (ssh-agent here; Pageant or the OpenSSH agent on Windows) holding the test key.
    #[cfg(unix)]
    if Command::new("ssh-agent").arg("-h").output().is_ok() {
        let sock = std::env::temp_dir().join(format!("celer-ssh-agent-{}", std::process::id()));
        let _ = std::fs::remove_file(&sock);
        let mut agent = Command::new("ssh-agent").arg("-D").arg("-a").arg(&sock).stdout(Stdio::null()).spawn().expect("ssh-agent");
        for _ in 0..50 {
            if sock.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let added = Command::new("ssh-add").arg(get(&s, "key")).env("SSH_AUTH_SOCK", &sock).output().expect("ssh-add");
        assert!(added.status.success(), "{}", String::from_utf8_lossy(&added.stderr));
        std::env::set_var("SSH_AUTH_SOCK", &sock);
        let mut by_agent = first.cfg.clone();
        by_agent.id = "ssh-test-agent".into();
        by_agent.ssh.auth = "agent".into();
        by_agent.ssh.key_path.clear();
        let prepared = ssh_prepared(&store, &by_agent);
        let report = crate::probe::run(&by_agent, prepared.connector.clone(), &prepared.route, prepared.ssh.as_deref());
        let _ = agent.kill();
        std::env::remove_var("SSH_AUTH_SOCK");
        let _ = std::fs::remove_file(&sock);
        assert!(report.ok, "{:?} {}", report.steps, report.error);
        assert!(report.steps[0].detail.contains("agente SSH"), "{}", report.steps[0].detail);
        eprintln!("SSH ✔ agente: {}", report.steps[0].detail);
    }

    // A wrong password: the SSH step fails, the database is not tried.
    let mut wrong = cfg.clone();
    wrong.id = "ssh-test-wrong".into();
    wrong.ssh.password = Some("mala".into());
    let prepared = ssh_prepared(&store, &wrong);
    let report = crate::probe::run(&wrong, prepared.connector.clone(), &prepared.route, prepared.ssh.as_deref());
    assert_eq!(report.steps.iter().map(|s| (s.id, s.status)).collect::<Vec<_>>(), [("ssh", "failed")], "{}", report.error);
    assert!(report.error.contains("no aceptó la autenticación"), "{}", report.error);

    // The same typed at the connect prompt (kept for this run): once refused and forgotten, or once the right one is
    // saved in the properties, it no longer shadows the saved one (#140).
    let mut typed = cfg.clone();
    typed.id = "ssh-test-typed".into();
    typed.ssh.password = None;
    let account = crate::model::ssh_account(&typed.id, "ssh-password");
    store.set_session_secret(&account, "mala");
    let e = (ssh_prepared(&store, &typed).connector)().err().expect("contraseña escrita mala").to_string();
    assert!(e.contains("no aceptó la autenticación por contraseña"), "{e}");
    store.set_password(&account, &get(&s, "password")).unwrap();
    assert!((ssh_prepared(&store, &typed).connector)().is_ok(), "the saved password replaces the mistyped one");
    crate::forget_free(&typed.id);
    store.set_session_secret(&account, "mala");
    store.delete_password(&account);
    let e = (ssh_prepared(&store, &typed).connector)().err().expect("sin contraseña").to_string();
    assert!(e.contains("falta la contraseña SSH"), "{e}");
    crate::forget_free(&typed.id);

    // A port nobody listens on behind the bastion: the forward step fails, the SSH one is fine.
    let mut closed = first.cfg.clone();
    closed.id = "ssh-test-closed".into();
    closed.port = Some(1);
    let prepared = ssh_prepared(&store, &closed);
    let report = crate::probe::run(&closed, prepared.connector.clone(), &prepared.route, prepared.ssh.as_deref());
    assert_eq!(report.steps.iter().map(|s| (s.id, s.status)).collect::<Vec<_>>(), [("ssh", "ok"), ("forward", "failed")], "{}", report.error);
    // And a session through it says it was the forward.
    let e = (prepared.connector)().err().expect("sin servidor detrás").to_string();
    assert!(e.contains("no pudo abrir la conexión"), "{e}");

    // An address the bastion cannot reach (its connection attempt would hang for minutes): the forward step fails in
    // a few seconds, and a session through it within the SSH login bound (#142).
    let mut unreachable = first.cfg.clone();
    unreachable.id = "ssh-test-unreachable".into();
    unreachable.host = "10.255.255.1".into();
    let prepared = ssh_prepared(&store, &unreachable);
    let t0 = Instant::now();
    let report = crate::probe::run(&unreachable, prepared.connector.clone(), &prepared.route, prepared.ssh.as_deref());
    eprintln!("SSH ✔ destino inalcanzable: {:?} en {:?} · {}", report.steps.iter().map(|s| (s.id, s.status)).collect::<Vec<_>>(), t0.elapsed(), report.error);
    assert_eq!(report.steps.iter().map(|s| (s.id, s.status)).collect::<Vec<_>>(), [("ssh", "ok"), ("forward", "failed")], "{}", report.error);
    assert!(t0.elapsed() < Duration::from_secs(12), "Probar conexión tardó {:?}", t0.elapsed());
    let t0 = Instant::now();
    let e = (prepared.connector)().err().expect("inalcanzable").to_string();
    eprintln!("  la sesión: {:?} · {e}", t0.elapsed());
    assert!(t0.elapsed() < Duration::from_secs(40), "conectar tardó {:?}", t0.elapsed());

    // Another key kept for the bastion: refused, never replaced in silence.
    let changed = sample_store("changed");
    let other_key = "AAAAC3NzaC1lZDI1NTE5AAAAIC41+NZJQtVUMQCd674m8Rz7ExbU516UV7jdMruaJXwy";
    let known = |host: &str, port: &str| if port == "22" { host.to_string() } else { format!("[{host}]:{port}") };
    std::fs::write(changed.dir.join("known_hosts"), format!("{} ssh-ed25519 {other_key}\n", known(&get(&s, "host"), &get(&s, "port")))).unwrap();
    let mut cfg = first.cfg.clone();
    cfg.id = "ssh-test-changed".into();
    let e = (ssh_prepared(&changed, &cfg).connector)().err().expect("clave cambiada").to_string();
    assert!(e.starts_with("SSH_HOST_CHANGED: ") && e.contains("known_hosts, línea 1"), "{e}");
    eprintln!("SSH ✔ clave cambiada rechazada: {e}");
    let _ = std::fs::remove_dir_all(&changed.dir);
    let _ = std::fs::remove_dir_all(&store.dir);
}

/// TLS with certificate validation through the tunnel (#141): the driver connects to 127.0.0.1 but checks the
/// certificate against the database server's name. Needs servers whose certificates name their container
/// (celer-pg, celer-mysql, celer-mariadb, celer-mssql), signed by the CA in CELER_SSH_TLS_CA, which the process trusts
/// (SSL_CERT_FILE on Linux). By the container's IP instead, PostgreSQL and SQL Server refuse the name; MySQL and
/// MariaDB check only the chain (the mysql crate cannot check another name than the one it connects to).
#[test]
fn ssh_tunnel_validates_tls_by_server_name() {
    let Some(s) = ssh_spec() else { return };
    if std::env::var("CELER_SSH_TLS_CA").is_err() {
        return;
    }
    let store = sample_store("tls");
    let engines: Vec<Tunnelled> = tunnelled_engines(&s).into_iter().filter(|t| matches!(t.cfg.kind, DbKind::Postgres | DbKind::Mysql | DbKind::Mssql)).collect();
    assert!(!engines.is_empty());
    trust_bastion(&store, &engines[0].cfg);
    for t in engines {
        let mut cfg = t.cfg.clone();
        cfg.encryption = "required".into();
        cfg.trust_cert = false;
        let encrypted = match cfg.kind {
            DbKind::Postgres => "SELECT CASE WHEN ssl THEN 1 ELSE 0 END FROM pg_stat_ssl WHERE pid = pg_backend_pid()",
            DbKind::Mysql => "SHOW SESSION STATUS LIKE 'Ssl_cipher'",
            _ => "SELECT CASE WHEN encrypt_option = 'TRUE' THEN 1 ELSE 0 END FROM sys.dm_exec_connections WHERE session_id = @@SPID",
        };
        let prepared = ssh_prepared(&store, &cfg);
        let mut d = (prepared.connector)().unwrap_or_else(|e| panic!("{}: TLS validado por el túnel: {e}", t.name));
        let (_, rows) = all_rows(d.as_mut(), encrypted);
        let on = if cfg.kind == DbKind::Mysql { !txt(&rows[0][1]).is_empty() } else { txt(&rows[0][0]) == "1" };
        assert!(on, "{}: cifrada", t.name);
        drop(d);
        crate::forget_free(&cfg.id);
        eprintln!("SSH ✔ {}: TLS validado con el nombre {}", t.name, cfg.host);

        // The same server by its IP: the certificate does not name it.
        let ip = Command::new("docker").args(["inspect", "-f", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", &cfg.host]).output().expect("docker inspect");
        let ip = String::from_utf8_lossy(&ip.stdout).trim().to_string();
        assert!(!ip.is_empty(), "{}: sin IP", t.name);
        let mut by_ip = cfg.clone();
        by_ip.id = format!("{}-ip", cfg.id);
        by_ip.host = ip.clone();
        let prepared = ssh_prepared(&store, &by_ip);
        let result = (prepared.connector)().map(|_| ());
        crate::forget_free(&by_ip.id);
        if cfg.kind == DbKind::Mysql {
            assert!(result.is_ok(), "{}: la cadena es válida: {:?}", t.name, result.err());
        } else {
            let e = result.err().unwrap_or_else(|| panic!("{}: {ip} no está en el certificado", t.name)).to_string();
            eprintln!("SSH ✔ {}: por la IP {ip}, rechazado: {e}", t.name);
        }
    }
    let _ = std::fs::remove_dir_all(&store.dir);
}

// ───────────────────────────────────────────────────────────────── a schema's foreign keys at once (#98)

use crate::model::SchemaForeignKey;

/// A foreign key as a comparable tuple: the two tables (database, schema, name), its name and both column lists.
type FkTuple = ([String; 3], String, Vec<String>, [String; 3], Vec<String>);

fn fk_tuples(keys: &[SchemaForeignKey]) -> Vec<FkTuple> {
    let obj = |o: &ObjectRef| [o.database.clone(), o.schema.clone(), o.name.clone()];
    let mut out: Vec<FkTuple> = keys.iter().map(|k| (obj(&k.table), k.name.clone(), k.columns.clone(), obj(&k.target), k.target_columns.clone())).collect();
    out.sort();
    out
}

/// The schema's foreign keys read in one catalog query are exactly the ones the explorer gives table by table (its
/// "fks" folder of each table: what the E-R diagram read before), and the SQL joining each key's tables column pair
/// by column pair, written for the dialect by dev/engine-sql.ts, finds every row that has the key set.
fn assert_schema_fks(d: &mut dyn Driver, kind: &str, path: &[&str]) -> Vec<SchemaForeignKey> {
    let path: Vec<String> = path.iter().map(|s| s.to_string()).collect();
    let t0 = Instant::now();
    let one = d.schema_foreign_keys(&path).unwrap_or_else(|e| panic!("{kind} {path:?}: {e}"));
    let one_ms = t0.elapsed().as_millis();
    let t1 = Instant::now();
    let each = crate::session::per_table_foreign_keys(d, &path).unwrap();
    println!("{kind} {path:?}: {} claves en una consulta ({one_ms} ms); tabla a tabla, {} ms", one.len(), t1.elapsed().as_millis());
    assert_eq!(fk_tuples(&one), fk_tuples(&each), "{kind} {path:?}: una consulta frente a tabla a tabla");
    // The joins the diagram's edges stand for, as the dialect writes them.
    let shape: Vec<serde_json::Value> = one
        .iter()
        .map(|k| {
            let (columns, target_columns): (Vec<String>, Vec<String>) = (k.columns.iter().map(|c| d.quote_ident(c)).collect(), k.target_columns.iter().map(|c| d.quote_ident(c)).collect());
            let (qualified, target) = (d.qualified_name(&k.table), d.qualified_name(&k.target));
            let set = columns.iter().map(|c| format!("{c} IS NOT NULL")).collect::<Vec<_>>().join(" AND ");
            let rows: usize = scalar(d, &format!("SELECT COUNT(*) FROM {qualified} WHERE {set}")).trim().parse().unwrap();
            json!({ "name": k.name, "qualified": qualified, "columns": columns, "targetQualified": target, "targetColumns": target_columns, "rows": rows })
        })
        .collect();
    run_generated(d, &generated(json!({ "kind": kind, "fks": shape })));
    one
}

/// The keys of the fixture every engine gets: a composite key whose order is not the table's column order, a key to
/// the table itself and one to a table of another schema (or database).
fn assert_fixture_keys(keys: &[SchemaForeignKey], hijo: &str, other: &str) {
    let find = |table: &str, cols: &[&str]| keys.iter().find(|k| k.table.name.eq_ignore_ascii_case(table) && k.columns.iter().map(|c| c.to_lowercase()).eq(cols.iter().map(|c| c.to_string())));
    let composite = find(hijo, &["x", "y"]).unwrap_or_else(|| panic!("clave compuesta de {hijo}: {keys:#?}"));
    assert_eq!(composite.target_columns.iter().map(|c| c.to_lowercase()).collect::<Vec<_>>(), ["b", "a"], "en el orden de la clave");
    assert!(composite.target.name.to_lowercase().ends_with("padre"));
    let own = find(hijo, &["jefe"]).expect("clave a la propia tabla");
    assert_eq!(own.target.name, own.table.name);
    let outside = keys.iter().find(|k| k.target.name.eq_ignore_ascii_case(other)).unwrap_or_else(|| panic!("clave a {other}: {keys:#?}"));
    assert_ne!((&outside.target.database, &outside.target.schema), (&outside.table.database, &outside.table.schema), "{outside:?}");
}

fn pg_cfg() -> Option<ConnConfig> {
    let s = spec("CELER_PG_TEST")?;
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Postgres;
    cfg.encryption = "off".into();
    cfg.host = get(&s, "host");
    cfg.port = get(&s, "port").parse().ok();
    cfg.user = get(&s, "user");
    cfg.password = Some(get(&s, "password"));
    cfg.database = get(&s, "dbname");
    Some(cfg)
}

fn mysql_cfg() -> Option<ConnConfig> {
    let url = std::env::var("CELER_MYSQL_TEST").ok()?;
    let rest = url.trim().strip_prefix("mysql://")?;
    let (auth, hostdb) = rest.rsplit_once('@')?;
    let (user, pass) = auth.split_once(':').unwrap_or((auth, ""));
    let (hostport, db) = hostdb.split_once('/').unwrap_or((hostdb, ""));
    let (host, port) = hostport.split_once(':').unwrap_or((hostport, "3306"));
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Mysql;
    cfg.host = host.into();
    cfg.port = port.parse().ok();
    cfg.user = user.into();
    cfg.password = Some(pass.into());
    cfg.database = db.into();
    cfg.encryption = "login".into();
    Some(cfg)
}

#[test]
fn pg_schema_foreign_keys() {
    let Some(cfg) = pg_cfg() else { return };
    let mut d = crate::postgres::PostgresDriver::connect(cfg).expect("conexión PostgreSQL");
    let d: &mut dyn Driver = &mut d;
    d.execute(
        "DROP SCHEMA IF EXISTS celer_fk CASCADE; CREATE SCHEMA celer_fk;
         CREATE TABLE celer_fk.padre (a int NOT NULL, b varchar(10) NOT NULL, nombre text, PRIMARY KEY (b, a));
         CREATE TABLE celer_fk.\"Hijo Raro\" (id int PRIMARY KEY, y int, x varchar(10), jefe int REFERENCES celer_fk.\"Hijo Raro\"(id),
           CONSTRAINT hijo_padre FOREIGN KEY (x, y) REFERENCES celer_fk.padre (b, a));
         CREATE TABLE celer_fk.nieto (id int PRIMARY KEY, hijo int REFERENCES celer_fk.\"Hijo Raro\"(id), cliente bigint REFERENCES public.customers(id));
         INSERT INTO celer_fk.padre VALUES (1, 'uno', 'P1'), (2, 'dos', 'P2');
         INSERT INTO celer_fk.\"Hijo Raro\" VALUES (1, 1, 'uno', NULL), (2, 2, 'dos', 1), (3, NULL, NULL, 1);
         INSERT INTO celer_fk.nieto VALUES (1, 1, (SELECT min(id) FROM public.customers)), (2, NULL, NULL);",
        10,
    )
    .unwrap();
    // A key to a partitioned table, from a plain table and from a partitioned one (#139): PostgreSQL keeps a copy of
    // it per partition of the referenced table, which is not a key of its own.
    d.execute(
        "CREATE TABLE celer_fk.part (id int, k int, PRIMARY KEY (id, k)) PARTITION BY RANGE (k);
         CREATE TABLE celer_fk.part1 PARTITION OF celer_fk.part FOR VALUES FROM (0) TO (10);
         CREATE TABLE celer_fk.part2 PARTITION OF celer_fk.part FOR VALUES FROM (10) TO (20);
         CREATE TABLE celer_fk.ref_part (id int PRIMARY KEY, pid int, pk int, FOREIGN KEY (pid, pk) REFERENCES celer_fk.part (id, k));
         CREATE TABLE celer_fk.ref_part_p (id int, pid int, pk int, FOREIGN KEY (pid, pk) REFERENCES celer_fk.part (id, k)) PARTITION BY RANGE (id);
         CREATE TABLE celer_fk.ref_part_p1 PARTITION OF celer_fk.ref_part_p FOR VALUES FROM (0) TO (10);
         INSERT INTO celer_fk.part VALUES (1, 1), (2, 12);
         INSERT INTO celer_fk.ref_part VALUES (1, 1, 1), (2, 2, 12);
         INSERT INTO celer_fk.ref_part_p VALUES (1, 2, 12);",
        10,
    )
    .unwrap();
    let keys = assert_schema_fks(d, "postgres", &["celer", "celer_fk"]);
    assert_fixture_keys(&keys, "Hijo Raro", "customers");
    for table in ["ref_part", "ref_part_p"] {
        let to_part: Vec<_> = keys.iter().filter(|k| k.table.name == table).collect();
        assert_eq!(to_part.len(), 1, "{table}: {to_part:#?}");
        assert_eq!(to_part[0].target.name, "part");
        let tables = |t: &str| vec!["celer".to_string(), "celer_fk".into(), "tables".into(), t.into(), "fks".into()];
        assert_eq!(d.children(&tables(table)).unwrap().len(), 1, "{table}: explorer");
    }
    // A partition keeps the key it inherits; its table DDL has it once.
    let part_fks = d.children(&["celer".to_string(), "celer_fk".into(), "tables".into(), "ref_part_p1".into(), "fks".into()]).unwrap();
    assert_eq!(part_fks.len(), 1, "{part_fks:#?}");
    let ddl = d.ddl(&ObjectRef::new("celer", "celer_fk", "ref_part", "table")).unwrap();
    assert_eq!(ddl.matches("FOREIGN KEY").count(), 1, "{ddl}");
    // The DDL runs: in a fresh schema, against a copy of the partitioned table.
    let fresh = ddl.replace("\"celer_fk\".", "\"celer_fk2\".").replace("celer_fk.", "celer_fk2.");
    d.execute(
        &format!(
            "DROP SCHEMA IF EXISTS celer_fk2 CASCADE; CREATE SCHEMA celer_fk2;
             CREATE TABLE celer_fk2.part (id int, k int, PRIMARY KEY (id, k)) PARTITION BY RANGE (k);
             CREATE TABLE celer_fk2.part1 PARTITION OF celer_fk2.part FOR VALUES FROM (0) TO (10);
             CREATE TABLE celer_fk2.part2 PARTITION OF celer_fk2.part FOR VALUES FROM (10) TO (20);
             {fresh}"
        ),
        10,
    )
    .unwrap_or_else(|e| panic!("{fresh}\n→ {e}"));
    d.execute("DROP SCHEMA celer_fk2 CASCADE", 10).unwrap();
    for schema in ["public", "sales"] {
        assert_schema_fks(d, "postgres", &["celer", schema]);
    }
}

#[test]
fn mysql_schema_foreign_keys() {
    let Some(cfg) = mysql_cfg() else { return };
    let db = cfg.database.clone();
    let mut d = crate::mysql::MysqlDriver::connect(cfg).expect("conexión MySQL/MariaDB");
    let d: &mut dyn Driver = &mut d;
    let info = d.server_info().unwrap();
    d.execute(
        "DROP TABLE IF EXISTS fk98_nieto; DROP TABLE IF EXISTS fk98_hijo; DROP TABLE IF EXISTS fk98_padre;
         CREATE TABLE fk98_padre (a INT NOT NULL, b VARCHAR(10) NOT NULL, nombre VARCHAR(20), PRIMARY KEY (b, a));
         CREATE TABLE fk98_hijo (id INT PRIMARY KEY, y INT, x VARCHAR(10), jefe INT,
           CONSTRAINT fk98_hijo_jefe FOREIGN KEY (jefe) REFERENCES fk98_hijo (id),
           CONSTRAINT fk98_hijo_padre FOREIGN KEY (x, y) REFERENCES fk98_padre (b, a));
         CREATE TABLE fk98_nieto (id INT PRIMARY KEY, hijo INT, CONSTRAINT fk98_nieto_hijo FOREIGN KEY (hijo) REFERENCES fk98_hijo (id));
         INSERT INTO fk98_padre VALUES (1, 'uno', 'P1'), (2, 'dos', 'P2');
         INSERT INTO fk98_hijo VALUES (1, 1, 'uno', NULL), (2, 2, 'dos', 1), (3, NULL, NULL, 1);
         INSERT INTO fk98_nieto VALUES (1, 1), (2, NULL);",
        10,
    )
    .unwrap();
    let keys = assert_schema_fks(d, "mysql", &[&db, &db]);
    println!("{info}");
    // The seed's second database ("shop") has keys of its own; a key to another database is drawn to it.
    let composite = keys.iter().find(|k| k.name == "fk98_hijo_padre").expect("clave compuesta");
    assert_eq!((composite.columns.join(","), composite.target_columns.join(",")), ("x,y".into(), "b,a".into()));
    assert!(keys.iter().any(|k| k.name == "fk98_hijo_jefe" && k.target.name == "fk98_hijo"));
    if d.databases().unwrap().iter().any(|n| n == "shop") {
        assert_schema_fks(d, "mysql", &["shop", "shop"]);
    }
    d.execute("DROP TABLE fk98_nieto; DROP TABLE fk98_hijo; DROP TABLE fk98_padre", 10).unwrap();
}

#[test]
fn mssql_schema_foreign_keys() {
    let Some(mut master) = mssql("master") else { return };
    master.execute("IF DB_ID('celer_test') IS NULL CREATE DATABASE celer_test", 10).unwrap();
    drop(master);
    let mut d = mssql("celer_test").unwrap();
    let d: &mut dyn Driver = &mut d;
    d.execute(
        "IF SCHEMA_ID('fk98') IS NULL EXEC('CREATE SCHEMA fk98');
         IF OBJECT_ID('fk98.nieto') IS NOT NULL DROP TABLE fk98.nieto;
         IF OBJECT_ID('fk98.[Hijo Raro]') IS NOT NULL DROP TABLE fk98.[Hijo Raro];
         IF OBJECT_ID('fk98.padre') IS NOT NULL DROP TABLE fk98.padre;
         IF OBJECT_ID('dbo.fk98_otro') IS NOT NULL DROP TABLE dbo.fk98_otro;
         CREATE TABLE dbo.fk98_otro (id int PRIMARY KEY);
         CREATE TABLE fk98.padre (a int NOT NULL, b nvarchar(10) NOT NULL, nombre nvarchar(20), CONSTRAINT pk_fk98_padre PRIMARY KEY (b, a));
         CREATE TABLE fk98.[Hijo Raro] (id int PRIMARY KEY, y int, x nvarchar(10), jefe int CONSTRAINT hijo_jefe REFERENCES fk98.[Hijo Raro](id),
           CONSTRAINT hijo_padre FOREIGN KEY (x, y) REFERENCES fk98.padre (b, a));
         CREATE TABLE fk98.nieto (id int PRIMARY KEY, hijo int CONSTRAINT nieto_hijo REFERENCES fk98.[Hijo Raro](id), otro int CONSTRAINT nieto_otro REFERENCES dbo.fk98_otro(id));
         INSERT INTO dbo.fk98_otro VALUES (7);
         INSERT INTO fk98.padre VALUES (1, N'uno', N'P1'), (2, N'dos', N'P2');
         INSERT INTO fk98.[Hijo Raro] VALUES (1, 1, N'uno', NULL), (2, 2, N'dos', 1), (3, NULL, NULL, 1);
         INSERT INTO fk98.nieto VALUES (1, 1, 7), (2, NULL, NULL);",
        10,
    )
    .unwrap();
    let keys = assert_schema_fks(d, "mssql", &["celer_test", "fk98"]);
    assert_fixture_keys(&keys, "Hijo Raro", "fk98_otro");
    assert_schema_fks(d, "mssql", &["celer_test", "dbo"]);
    // The seeded demo database, when it is there.
    if d.databases().unwrap().iter().any(|n| n == "celerdemo") {
        assert_schema_fks(d, "mssql", &["celerdemo", "dbo"]);
    }
}

#[test]
fn sqlite_schema_foreign_keys() {
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Sqlite;
    cfg.file_path = ":memory:".into();
    let mut d = crate::sqlite::SqliteDriver::connect(cfg).expect("SQLite en memoria");
    let d: &mut dyn Driver = &mut d;
    d.execute(
        "PRAGMA foreign_keys = ON;
         CREATE TABLE padre (a INTEGER NOT NULL, b TEXT NOT NULL, nombre TEXT, PRIMARY KEY (b, a));
         CREATE TABLE \"Hijo Raro\" (id INTEGER PRIMARY KEY, y INTEGER, x TEXT, jefe INTEGER REFERENCES \"Hijo Raro\"(id),
           CONSTRAINT hijo_padre FOREIGN KEY (x, y) REFERENCES padre (b, a));
         CREATE TABLE nieto (id INTEGER PRIMARY KEY, hijo INTEGER REFERENCES \"Hijo Raro\", p_b TEXT, p_a INTEGER,
           FOREIGN KEY (p_b, p_a) REFERENCES padre);
         INSERT INTO padre VALUES (1, 'uno', 'P1'), (2, 'dos', 'P2');
         INSERT INTO \"Hijo Raro\" VALUES (1, 1, 'uno', NULL), (2, 2, 'dos', 1), (3, NULL, NULL, 1);
         INSERT INTO nieto VALUES (1, 1, 'dos', 2), (2, NULL, NULL, NULL);",
        10,
    )
    .unwrap();
    let keys = assert_schema_fks(d, "sqlite", &["main", "main"]);
    let composite = keys.iter().find(|k| k.table.name == "Hijo Raro" && k.columns.len() == 2).expect("clave compuesta");
    assert_eq!((composite.columns.clone(), composite.target_columns.clone()), (vec!["x".to_string(), "y".into()], vec!["b".to_string(), "a".into()]));
    // REFERENCES without columns: the referenced table's primary key, in its order.
    let implicit = keys.iter().find(|k| k.table.name == "nieto" && k.target.name == "padre").expect("clave sin columnas");
    assert_eq!(implicit.target_columns, ["b", "a"]);
    assert!(keys.iter().any(|k| k.table.name == "nieto" && k.target.name == "Hijo Raro" && k.target_columns == ["id"]));
    // A REFERENCES written in another case, and the tables of an attached database (#158): the target is the table
    // node the explorer and the E-R diagram have (same path, the catalog's name).
    d.execute(
        "CREATE TABLE Customers (Id INTEGER PRIMARY KEY);
         CREATE TABLE orders (id INTEGER PRIMARY KEY, cust INTEGER REFERENCES customers(id));
         INSERT INTO Customers VALUES (1); INSERT INTO orders VALUES (1, 1);
         ATTACH ':memory:' AS aux;
         CREATE TABLE aux.Clientes (id INTEGER PRIMARY KEY);
         CREATE TABLE aux.pedidos (id INTEGER PRIMARY KEY, cliente INTEGER REFERENCES CLIENTES);
         INSERT INTO aux.Clientes VALUES (1); INSERT INTO aux.pedidos VALUES (1, 1);",
        10,
    )
    .unwrap();
    for (db, from, to) in [("main", "orders", "Customers"), ("aux", "pedidos", "Clientes")] {
        let keys = assert_schema_fks(d, "sqlite", &[db, "main"]);
        let id = |o: &ObjectRef| (o.database.clone(), o.schema.clone(), o.name.clone());
        let tables: Vec<_> = d
            .children(&[db.to_string(), "main".into(), "tables".into()])
            .unwrap()
            .iter()
            .filter_map(|n| n.obj.as_ref().map(id))
            .collect();
        let key = keys.iter().find(|k| k.table.name == from).unwrap_or_else(|| panic!("{db}: {keys:#?}"));
        assert_eq!(key.target.name, to);
        assert!(tables.contains(&id(&key.target)) && tables.contains(&id(&key.table)), "{db}: {key:?} / {tables:?}");
        let explorer = d.children(&[db.to_string(), "main".into(), "tables".into(), from.into(), "fks".into()]).unwrap();
        assert_eq!(explorer[0].obj.as_ref().map(id), Some(id(&key.target)), "{db}: explorer");
    }
}

/// Generic ODBC against PostgreSQL's ODBC driver (psqlODBC), when CELER_ODBC_TEST gives its connection string and
/// CELER_ODBC_LIB the driver manager (unixODBC's libodbc.so.2; odbc32.dll on Windows).
#[test]
fn odbc_schema_foreign_keys() {
    let (Ok(conn), Ok(lib)) = (std::env::var("CELER_ODBC_TEST"), std::env::var("CELER_ODBC_LIB")) else { return };
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Odbc;
    cfg.odbc_conn_str = conn;
    let mut d = crate::odbc_driver::OdbcDriver::connect(cfg, lib).expect("conexión ODBC");
    let d: &mut dyn Driver = &mut d;
    println!("ODBC: {}", d.server_info().unwrap());
    let keys = assert_schema_fks(d, "odbc", &[]);
    assert!(!keys.is_empty(), "las claves de la fuente");
}

/// Informix (DRDA and JDBC): the fixture's keys in database celer, compared with the per-table reading.
fn informix_schema_fks(via: &str, d: &mut dyn Driver) {
    d.execute(
        "DROP TABLE IF EXISTS fk98_nieto; DROP TABLE IF EXISTS fk98_hijo; DROP TABLE IF EXISTS fk98_padre; DROP TABLE IF EXISTS fk98_otro;
         CREATE TABLE fk98_padre (a INT NOT NULL, b VARCHAR(10) NOT NULL, nombre VARCHAR(20), PRIMARY KEY (b, a) CONSTRAINT fk98_padre_pk);
         CREATE TABLE fk98_hijo (id INT PRIMARY KEY, y INT, x VARCHAR(10), jefe INT,
           FOREIGN KEY (jefe) REFERENCES fk98_hijo (id) CONSTRAINT fk98_hijo_jefe,
           FOREIGN KEY (x, y) REFERENCES fk98_padre (b, a) CONSTRAINT fk98_hijo_padre);
         CREATE TABLE fk98_nieto (id INT PRIMARY KEY, hijo INT REFERENCES fk98_hijo (id) CONSTRAINT fk98_nieto_hijo);
         INSERT INTO fk98_padre VALUES (1, 'uno', 'P1');
         INSERT INTO fk98_padre VALUES (2, 'dos', 'P2');
         INSERT INTO fk98_hijo VALUES (1, 1, 'uno', NULL);
         INSERT INTO fk98_hijo VALUES (2, 2, 'dos', 1);
         INSERT INTO fk98_hijo VALUES (3, NULL, NULL, 1);
         INSERT INTO fk98_nieto VALUES (1, 1);
         INSERT INTO fk98_nieto VALUES (2, NULL)",
        10,
    )
    .unwrap_or_else(|e| panic!("{via}: {e}"));
    let keys = assert_schema_fks(d, "informix", &["celer"]);
    let composite = keys.iter().find(|k| k.name == "fk98_hijo_padre").unwrap_or_else(|| panic!("{via}: {keys:#?}"));
    assert_eq!((composite.columns.join(","), composite.target_columns.join(",")), ("x,y".into(), "b,a".into()), "{via}");
    assert!(keys.iter().any(|k| k.name == "fk98_hijo_jefe" && k.target.name == "fk98_hijo"), "{via}");
    assert!(keys.iter().any(|k| k.table.name == "celer_t" && k.target.name == "celer_p"), "{via}: la clave del seed");
    // The seeded demo database, when it is there.
    if d.databases().unwrap().iter().any(|n| n.trim() == "celerdemo") {
        assert_schema_fks(d, "informix", &["celerdemo"]);
    }
}

/// A synthetic schema like the one of #98 (about 1,500 tables, a key every few tables), in its own database: the
/// diagram of one table (big_0005, with a key to big_0004 and one to big_0000) reads every key of the schema in one
/// query, then the columns of the tables on show. Built
/// once (a few minutes); the timings of both protocols are printed and must stay near a second.
#[test]
fn informix_large_schema_fks() {
    const TABLES: usize = 1500;
    let Some((cfg, lib)) = informix_cfg() else { return };
    let drda = drda_connect(lib);
    let mut ifx_cfg = cfg.clone();
    ifx_cfg.database = "sysmaster".into();
    let mut admin = drda(ifx_cfg).expect("conexión a sysmaster");
    let exists = scalar(admin.as_mut(), "SELECT COUNT(*) FROM sysdatabases WHERE name = 'celer_big'").trim() == "1";
    drop(admin);
    let mut big = cfg.clone();
    big.database = "celer_big".into();
    if !exists || {
        let mut d = drda(big.clone()).unwrap();
        scalar(d.as_mut(), "SELECT COUNT(*) FROM systables WHERE tabid >= 100 AND tabname LIKE 'big_%'").trim() != TABLES.to_string()
    } {
        let mut d = drda(cfg.clone()).unwrap();
        let _ = d.execute("DROP DATABASE IF EXISTS celer_big", 10);
        d.execute("CREATE DATABASE celer_big WITH LOG", 10).unwrap();
        drop(d);
        let mut d = drda(big.clone()).unwrap();
        let t0 = Instant::now();
        for i in 0..TABLES {
            // Every fourth table points to the one before it, and every tenth to big_0000 (many keys to one table).
            let mut cols = format!("id INT PRIMARY KEY, nombre VARCHAR(40), alta DATE, importe DECIMAL(10,2)");
            if i % 4 == 1 {
                cols.push_str(&format!(", prev INT REFERENCES big_{:04}(id)", i - 1));
            }
            if i % 10 == 5 {
                cols.push_str(", raiz INT REFERENCES big_0000(id)");
            }
            d.execute(&format!("CREATE TABLE big_{i:04} ({cols})"), 10).unwrap();
        }
        println!("esquema sintético: {TABLES} tablas creadas en {:?}", t0.elapsed());
    }
    let jdbc = informix_jdbc_cfg().map(|(mut jcfg, rt)| {
        jcfg.database = "celer_big".into();
        (jcfg, jdbc_connect(rt))
    });
    let mut runs: Vec<(&str, ConnConfig, &Connect)> = vec![("DRDA", big.clone(), &drda)];
    if let Some((jcfg, connect)) = jdbc.as_ref() {
        runs.push(("JDBC", jcfg.clone(), connect));
    }
    for (via, cfg, connect) in runs {
        let mut d = connect(cfg).unwrap_or_else(|e| panic!("{via}: {e}"));
        let d = d.as_mut();
        let centre = ObjectRef { database: "celer_big".into(), schema: "informix".into(), name: "big_0005".into(), kind: "table".into() };
        // What openErDiagram does for one table: the folders, the tables, every key at once, then the columns of the
        // table and its neighbours.
        let t0 = Instant::now();
        let folders = d.children(&["celer_big".to_string()]).unwrap();
        let tables_path = folders.iter().find(|n| n.path.last().map(String::as_str) == Some("tables")).unwrap().path.clone();
        let tables = d.children(&tables_path).unwrap();
        let listed = t0.elapsed();
        let t1 = Instant::now();
        let keys = d.schema_foreign_keys(&["celer_big".to_string()]).unwrap();
        let mut read_keys = t1.elapsed();
        // A server just restarted (the row-history test does) reads its catalog from disk the first time: the bound
        // is for a warm one, so a slow first read is timed again (#206).
        if read_keys >= Duration::from_secs(5) {
            println!("Informix por {via}: claves en frío {read_keys:?}, se mide otra vez");
            let t = Instant::now();
            d.schema_foreign_keys(&["celer_big".to_string()]).unwrap();
            read_keys = t.elapsed();
        }
        let around: Vec<ObjectRef> = keys
            .iter()
            .filter_map(|k| if k.table.name == centre.name { Some(k.target.clone()) } else if k.target.name == centre.name { Some(k.table.clone()) } else { None })
            .collect();
        let t2 = Instant::now();
        d.table_columns(&centre).unwrap();
        for obj in &around {
            d.table_columns(obj).unwrap();
        }
        let columns = t2.elapsed();
        let total = t0.elapsed();
        println!(
            "Informix por {via}, {} tablas: diagrama de big_0005 en {total:?} (lista de tablas {listed:?}; {} claves en una consulta {read_keys:?}; columnas de {} tablas {columns:?})",
            tables.len(),
            keys.len(),
            around.len() + 1
        );
        assert!(tables.len() >= TABLES, "{via}: {}", tables.len());
        assert_eq!(keys.len(), TABLES / 4 + TABLES / 10, "{via}");
        // What the diagram did before: the keys of each table in turn (one explorer call per table).
        let t3 = Instant::now();
        let each = crate::session::per_table_foreign_keys(d, &["celer_big".to_string()]).unwrap();
        println!("Informix por {via}: antes, tabla a tabla, {} claves en {:?}", each.len(), t3.elapsed());
        assert_eq!(fk_tuples(&keys), fk_tuples(&each), "{via}");
        assert!(read_keys < Duration::from_secs(5), "{via}: leer las claves tardó {read_keys:?}");
    }
}

/// #97, measured: where the time goes when Informix ends an idle session (onmode -z, as a server's idle timeout
/// does): noticing the dead connection, opening another and the guard's replay, and the whole next query.
fn informix_recovery_breakdown(via: &str, connect: &Connector, admin: &mut dyn Driver) {
    const SID: &str = "SELECT DBINFO('sessionid') FROM systables WHERE tabid = 1";
    // Raw driver: how long a ping on the dead connection takes to fail.
    let mut raw = connect().unwrap();
    let sid = scalar(raw.as_mut(), SID);
    if !informix_kill(admin, &sid) {
        return;
    }
    let t = Instant::now();
    let ping = raw.ping();
    let detect = t.elapsed();
    let t = Instant::now();
    let q = raw.execute(SID, 10).map(|_| ());
    let query_fail = t.elapsed();
    drop(raw);
    let t = Instant::now();
    let fresh = connect().unwrap();
    let reconnect = t.elapsed();
    drop(fresh);
    // Through the guard, as the app: idle for 5 minutes (checked before use), and in use (the query finds it).
    let mut g = guarded(DbKind::Informix, connect, "", "celer");
    let sid = scalar(&mut g, SID);
    informix_kill(admin, &sid);
    g.pretend_idle(Duration::from_secs(300));
    let t = Instant::now();
    let out = g.execute(SID, 10).unwrap();
    let idle_total = t.elapsed();
    let sid = scalar(&mut g, SID);
    informix_kill(admin, &sid);
    let t = Instant::now();
    let out2 = g.execute(SID, 10).unwrap();
    let busy_total = t.elapsed();
    eprintln!(
        "{via} #97: ping en la conexión muerta {detect:?} ({}); consulta en ella {query_fail:?} ({}); conexión nueva {reconnect:?}; \
         con la sesión parada 5 min, la consulta siguiente {idle_total:?} {:?}; sin pausa {busy_total:?} {:?}",
        ping.err().map(|e| e.to_string()).unwrap_or("¡respondió!".into()).replace('\n', " · "),
        q.err().map(|e| e.to_string()).unwrap_or("¡respondió!".into()).replace('\n', " · "),
        out.messages,
        out2.messages
    );
}

#[test]
fn informix_recovery_measured() {
    if let Some((cfg, lib)) = informix_cfg() {
        let mut admin_cfg = cfg.clone();
        admin_cfg.database = "sysadmin".into();
        let mut admin = crate::odbc_driver::OdbcDriver::connect(admin_cfg, lib.clone()).expect("sysadmin");
        let connect: Connector = std::sync::Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::odbc_driver::OdbcDriver::connect(cfg.clone(), lib.clone())?) as Box<dyn Driver>) });
        informix_recovery_breakdown("DRDA", &connect, &mut admin);
    }
    if let Some((cfg, rt)) = informix_jdbc_cfg() {
        let mut admin_cfg = cfg.clone();
        admin_cfg.database = "sysadmin".into();
        let mut admin = crate::jdbc::connect(admin_cfg, rt.clone()).expect("sysadmin por JDBC");
        let connect: Connector = std::sync::Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::jdbc::connect(cfg.clone(), rt.clone())?) as Box<dyn Driver>) });
        informix_recovery_breakdown("JDBC", &connect, &mut admin);
    }
}

// ───────────────────────────────────────────────────────────────── a connection cut without a word (#97)

/// A TCP proxy for the tests, in front of a real server: `silence` makes every connection it carries so far go quiet
/// (what arrives is swallowed both ways, the sockets stay open), as a firewall, a NAT or a server's idle timeout whose
/// close never reaches the client. New connections go through as usual.
struct Blackhole {
    port: u16,
    next: Arc<AtomicUsize>,
    quiet_below: Arc<AtomicUsize>,
    /// Both ends of every connection, closed when the proxy goes: a driver still waiting on a silenced one (the
    /// guard left it on its own thread) then gets its error and ends, instead of keeping the process from exiting.
    sockets: Arc<parking_lot::Mutex<Vec<std::net::TcpStream>>>,
}

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

impl Blackhole {
    fn to(target: String) -> Blackhole {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let next = Arc::new(AtomicUsize::new(0));
        let quiet_below = Arc::new(AtomicUsize::new(0));
        let sockets: Arc<parking_lot::Mutex<Vec<std::net::TcpStream>>> = Arc::default();
        let (n, q, all) = (next.clone(), quiet_below.clone(), sockets.clone());
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let seq = n.fetch_add(1, Ordering::SeqCst);
                let Ok(server) = std::net::TcpStream::connect(&target) else { continue };
                all.lock().extend([client.try_clone().unwrap(), server.try_clone().unwrap()]);
                for (mut from, mut to) in [(client.try_clone().unwrap(), server.try_clone().unwrap()), (server, client)] {
                    let q = q.clone();
                    std::thread::spawn(move || {
                        use std::io::Read;
                        let mut buf = [0u8; 16384];
                        while let Ok(n) = from.read(&mut buf) {
                            if n == 0 {
                                let _ = to.shutdown(std::net::Shutdown::Write);
                                break;
                            }
                            if seq < q.load(Ordering::SeqCst) {
                                continue; // gone quiet: nothing passes, nothing is closed
                            }
                            if to.write_all(&buf[..n]).is_err() {
                                break;
                            }
                        }
                    });
                }
            }
        });
        Blackhole { port, next, quiet_below, sockets }
    }

    /// Every connection open now stops answering.
    fn silence(&self) {
        self.quiet_below.store(self.next.load(Ordering::SeqCst), Ordering::SeqCst);
    }
}

impl Drop for Blackhole {
    fn drop(&mut self) {
        for s in self.sockets.lock().drain(..) {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// What the silent-cut test needs of an engine: how to ask the session's database, and (optionally) a query that
/// tells manual mode, with its answer there.
struct SilentCase<'a> {
    engine: &'a str,
    kind: DbKind,
    database: &'a str,
    current_db: &'a str,
    manual: Option<(&'a str, &'a str)>,
    /// A statement that leaves session state a new connection would lose (a SET, a #temp table).
    state: &'a str,
}

/// #97 on a real engine: a watched session idle for a while whose connection went quiet answers the next query in
/// about PING_LIMIT plus a login (not after the system's TCP timeout), on a new connection in the same database and
/// the same transaction mode.
fn silent_cut_suite(case: SilentCase, connect: &Connector, proxy: &Blackhole) {
    let SilentCase { engine, kind, database, current_db, manual, state } = case;
    let mut g = guarded(kind, connect, "", database);
    assert_eq!(scalar(&mut g, current_db).trim(), database, "{engine}: la base pedida");
    proxy.silence();
    g.pretend_idle(Duration::from_secs(300));
    let t0 = Instant::now();
    let out = g.execute(current_db, 10).unwrap_or_else(|e| panic!("{engine}: tras el corte silencioso → {e}"));
    let took = t0.elapsed();
    eprintln!("{engine} #97: conexión muda tras 5 min parada → resultado en {took:?}; {:?}", out.messages);
    assert_eq!(txt(&out.results[0].rows[0][0]).trim(), database, "{engine}: en la misma base");
    assert!(out.messages.iter().any(|m| m.starts_with(RECOVERED)), "{engine}: {:?}", out.messages);
    assert!(took < Duration::from_millis(2500), "{engine}: {took:?}");

    // Manual mode is kept on the new connection.
    g.set_autocommit(false).unwrap();
    proxy.silence();
    g.pretend_idle(Duration::from_secs(300));
    let t0 = Instant::now();
    let out = g.execute(current_db, 10).unwrap_or_else(|e| panic!("{engine}, modo manual: {e}"));
    eprintln!("{engine} #97, modo manual: {:?}; {:?}", t0.elapsed(), out.messages);
    assert!(out.messages.iter().any(|m| m.starts_with(RECOVERED)), "{engine}: {:?}", out.messages);
    if let Some((sql, want)) = manual {
        assert_eq!(scalar(&mut g, sql).trim(), want, "{engine}: sigue en modo manual");
    }
    g.rollback().unwrap();
    g.set_autocommit(true).unwrap();
    // «Mantener viva»: the check of a session idle long enough, as connWatch.ts asks for it.
    g.pretend_idle(Duration::from_secs(250));
    let h = g.keep_alive(Duration::from_secs(240)).expect("comprobada");
    assert!(h.ok && !h.reconnected, "{engine}: {h:?}");
    stateful_silent_cut(engine, &mut g, state, current_db, proxy);
}

/// #143: with session state, the check before use of a connection gone quiet waits longer than without, but not for
/// ever (STATEFUL_PING_LIMIT, then SESSION_LOST naming the state), and «Detener» ends the wait at once.
fn stateful_silent_cut(engine: &str, g: &mut Guarded, state: &str, probe: &str, proxy: &Blackhole) {
    g.execute(state, 10).unwrap_or_else(|e| panic!("{engine}: {state}: {e}"));
    proxy.silence();
    g.pretend_idle(Duration::from_secs(300));
    let cancel = g.canceller();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        cancel();
    });
    let t0 = Instant::now();
    let e = g.execute(probe, 10).unwrap_err().to_string();
    stopper.join().unwrap();
    eprintln!("{engine} #143: Detener durante la comprobación → {:?}; {e}", t0.elapsed());
    assert!(t0.elapsed() < Duration::from_secs(2), "{engine}: {:?}", t0.elapsed());
    assert!(e.starts_with("SESSION_LOST: Detenido"), "{engine}: {e}");
    let out = g.execute(probe, 10).unwrap_or_else(|e| panic!("{engine}: después de Detener → {e}"));
    assert!(!out.results.is_empty(), "{engine}");

    g.execute(state, 10).unwrap();
    proxy.silence();
    g.pretend_idle(Duration::from_secs(300));
    let t0 = Instant::now();
    let e = g.execute(probe, 10).unwrap_err().to_string();
    let took = t0.elapsed();
    eprintln!("{engine} #143: con estado, conexión muda → {took:?}; {e}");
    assert!(took < crate::guard::STATEFUL_PING_LIMIT + Duration::from_secs(5), "{engine}: {took:?}");
    assert!(e.starts_with("SESSION_LOST:"), "{engine}: {e}");
    assert!(!g.execute(probe, 10).unwrap().results.is_empty(), "{engine}: la siguiente, en otra conexión");
}

/// The same server reached through a Blackhole: `host`/`port` of the config point to the proxy.
fn through(cfg: &ConnConfig, default_port: u16) -> (ConnConfig, Blackhole) {
    let proxy = Blackhole::to(format!("{}:{}", if cfg.host == "localhost" { "127.0.0.1" } else { cfg.host.as_str() }, cfg.port.unwrap_or(default_port)));
    let mut via = cfg.clone();
    via.host = "127.0.0.1".into();
    via.port = Some(proxy.port);
    (via, proxy)
}

#[test]
fn pg_silent_cut() {
    let Some(cfg) = pg_cfg() else { return };
    let (cfg, proxy) = through(&cfg, 5432);
    let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::postgres::PostgresDriver::connect(cfg.clone())?) as Box<dyn Driver>) });
    let case = SilentCase { engine: "PostgreSQL", kind: DbKind::Postgres, database: "celer", current_db: "SELECT current_database()", manual: Some(("SELECT (now() <> statement_timestamp())::text", "true")), state: "SET application_name = 'celer-143'" };
    silent_cut_suite(case, &connect, &proxy);
}

#[test]
fn mysql_silent_cut() {
    let Some(cfg) = mysql_cfg() else { return };
    let (cfg, proxy) = through(&cfg, 3306);
    let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::mysql::MysqlDriver::connect(cfg.clone())?) as Box<dyn Driver>) });
    let case = SilentCase { engine: "MySQL/MariaDB", kind: DbKind::Mysql, database: "shop", current_db: "SELECT DATABASE()", manual: Some(("SELECT @@autocommit", "0")), state: "SET @celer_143 = 1" };
    silent_cut_suite(case, &connect, &proxy);
}

#[test]
fn mssql_silent_cut() {
    let Some(cfg) = mssql_cfg("master") else { return };
    let (cfg, proxy) = through(&cfg, 1433);
    let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::mssql::MssqlDriver::connect(cfg.clone())?) as Box<dyn Driver>) });
    let case = SilentCase { engine: "SQL Server", kind: DbKind::Mssql, database: "celer_test", current_db: "SELECT DB_NAME()", manual: Some(("SELECT @@OPTIONS & 2", "2")), state: "CREATE TABLE #celer_143 (a int)" };
    silent_cut_suite(case, &connect, &proxy);
}

#[test]
fn informix_silent_cut() {
    const DB: &str = "SELECT TRIM(DBINFO('dbname')) FROM systables WHERE tabid = 1";
    if let Some((cfg, lib)) = informix_cfg() {
        let (mut cfg, proxy) = through(&cfg, 9089);
        cfg.database = "celerdemo".into();
        let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::odbc_driver::OdbcDriver::connect(cfg.clone(), lib.clone())?) as Box<dyn Driver>) });
        silent_cut_suite(SilentCase { engine: "Informix DRDA", kind: DbKind::Informix, database: "celer", current_db: DB, manual: None, state: "SET ISOLATION TO DIRTY READ" }, &connect, &proxy);
    }
    if let Some((cfg, rt)) = informix_jdbc_cfg() {
        let (mut cfg, proxy) = through(&cfg, 9088);
        cfg.database = "celerdemo".into();
        let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::jdbc::connect(cfg.clone(), rt.clone())?) as Box<dyn Driver>) });
        silent_cut_suite(SilentCase { engine: "Informix JDBC", kind: DbKind::Informix, database: "celer", current_db: DB, manual: None, state: "SET ISOLATION TO DIRTY READ" }, &connect, &proxy);
    }
}

/// Generic ODBC (psqlODBC, CELER_ODBC_TEST with Server= and Port=): its check is a catalog call.
#[test]
fn odbc_silent_cut() {
    let (Ok(conn), Ok(lib)) = (std::env::var("CELER_ODBC_TEST"), std::env::var("CELER_ODBC_LIB")) else { return };
    let value = |key: &str| conn.split(';').find_map(|p| p.split_once('=').filter(|(k, _)| k.trim().eq_ignore_ascii_case(key)).map(|(_, v)| v.trim().to_string()));
    let (Some(server), Some(port)) = (value("Server"), value("Port")) else { return };
    let proxy = Blackhole::to(format!("{}:{port}", if server == "localhost" { "127.0.0.1" } else { server.as_str() }));
    let via: String = conn.split(';').filter(|p| !p.trim().is_empty()).map(|p| match p.split_once('=') {
        Some((k, _)) if k.trim().eq_ignore_ascii_case("Server") => "Server=127.0.0.1".to_string(),
        Some((k, _)) if k.trim().eq_ignore_ascii_case("Port") => format!("Port={}", proxy.port),
        _ => p.to_string(),
    }).collect::<Vec<_>>().join(";");
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Odbc;
    cfg.odbc_conn_str = via;
    let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::odbc_driver::OdbcDriver::connect(cfg.clone(), lib.clone())?) as Box<dyn Driver>) });
    let mut g = guarded(DbKind::Odbc, &connect, "", "");
    assert_eq!(scalar(&mut g, "SELECT 1").trim(), "1");
    proxy.silence();
    g.pretend_idle(Duration::from_secs(300));
    let t0 = Instant::now();
    let out = g.execute("SELECT 1", 10).unwrap_or_else(|e| panic!("ODBC: {e}"));
    eprintln!("ODBC #97: conexión muda → resultado en {:?}; {:?}", t0.elapsed(), out.messages);
    assert!(out.messages.iter().any(|m| m.starts_with(RECOVERED)), "{:?}", out.messages);
    assert!(t0.elapsed() < Duration::from_millis(2500));
    stateful_silent_cut("ODBC", &mut g, "SET application_name = 'celer-143'", "SELECT 1", &proxy);
}

/// #233: a session that moved to another database (the console's picker, USE, DATABASE) does not hand its
/// connection to the pool: the next session with no database of its own starts where the connection starts.
fn pool_keeps_the_default_database(engine: &str, kind: DbKind, connect: &Connector, other: &str) {
    let key = format!("engine-test-pool-home-{engine}");
    let mut a = guarded(kind, connect, &key, "");
    let home = a.current_database().unwrap_or_else(|e| panic!("{engine}: {e}"));
    // "": any other database the server lists (generic ODBC reaches any engine).
    let listed = if other.is_empty() { a.databases().unwrap_or_default() } else { vec![] };
    let other = if other.is_empty() { listed.iter().map(|d| d.trim()).find(|d| !d.eq_ignore_ascii_case(home.trim())).unwrap_or("") } else { other };
    if let Err(e) = a.use_database(other) {
        eprintln!("{engine} #233: no puede cambiar de base ({e}); sin prueba");
        return;
    }
    let moved = a.current_database().unwrap();
    if !moved.trim().eq_ignore_ascii_case(other) {
        // psqlODBC takes SQL_ATTR_CURRENT_CATALOG and stays where it is: nothing to hand on in another database.
        eprintln!("{engine} #233: el driver no cambia de base (sigue en {moved:?}); sin prueba");
        return;
    }
    drop(a);
    let mut b = guarded(kind, connect, &key, "");
    let now = b.current_database().unwrap();
    eprintln!("{engine} #233: sesion nueva tras cambiar de base: {now:?} (la de la conexion: {home:?}, reutilizada: {})", b.reused);
    assert_eq!(now.trim(), home.trim(), "{engine}: la sesion nueva empieza en la base de la conexion");
    drop(b);
    // Without a switch the connection is still handed on.
    let mut c = guarded(kind, connect, &key, "");
    assert!(c.reused, "{engine}: la conexion libre se reutiliza");
    assert_eq!(c.current_database().unwrap().trim(), home.trim());
    drop(c);
    crate::guard::pool_forget(&format!("engine-test-{key}"));
}

#[test]
fn pool_sessions_start_in_the_default_database() {
    if let Some(mut cfg) = pg_cfg() {
        cfg.database.clear();
        let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::postgres::PostgresDriver::connect(cfg.clone())?) as Box<dyn Driver>) });
        pool_keeps_the_default_database("PostgreSQL", DbKind::Postgres, &connect, "postgres");
    }
    if let Some(mut cfg) = mysql_cfg() {
        cfg.database.clear();
        let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::mysql::MysqlDriver::connect(cfg.clone())?) as Box<dyn Driver>) });
        pool_keeps_the_default_database("MySQL/MariaDB", DbKind::Mysql, &connect, "shop");
    }
    if let Some((cfg, lib)) = informix_cfg() {
        let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::odbc_driver::OdbcDriver::connect(cfg.clone(), lib.clone())?) as Box<dyn Driver>) });
        pool_keeps_the_default_database("Informix DRDA", DbKind::Informix, &connect, "sysmaster");
    }
    if let Some((cfg, rt)) = informix_jdbc_cfg() {
        let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::jdbc::connect(cfg.clone(), rt.clone())?) as Box<dyn Driver>) });
        pool_keeps_the_default_database("Informix JDBC", DbKind::Informix, &connect, "sysmaster");
    }
    if let (Ok(conn), Ok(lib)) = (std::env::var("CELER_ODBC_TEST"), std::env::var("CELER_ODBC_LIB")) {
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Odbc;
        cfg.odbc_conn_str = conn;
        let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::odbc_driver::OdbcDriver::connect(cfg.clone(), lib.clone())?) as Box<dyn Driver>) });
        pool_keeps_the_default_database("ODBC", DbKind::Odbc, &connect, "");
    }
}

/// «Probar conexión» with a database that does not exist: the login step is OK, the database step fails, and the
/// hint says the database does not exist (#71, #240 SQL Server, #241 Informix DRDA and JDBC).
#[test]
fn probe_a_missing_database_on_every_engine() {
    let mut cases: Vec<(&str, ConnConfig, Connector)> = Vec::new();
    let mut add = |name: &'static str, mut cfg: ConnConfig, open: Arc<dyn Fn(ConnConfig) -> anyhow::Result<Box<dyn Driver>> + Send + Sync>| {
        cfg.database = "celer_no_such_db".into();
        let c = cfg.clone();
        cases.push((name, cfg, Arc::new(move || open(c.clone()))));
    };
    if let Some(cfg) = pg_cfg() {
        add("PostgreSQL", cfg, Arc::new(|c| Ok(Box::new(crate::postgres::PostgresDriver::connect(c)?) as Box<dyn Driver>)));
    }
    if let Some(cfg) = mysql_cfg() {
        add("MySQL/MariaDB", cfg, Arc::new(|c| Ok(Box::new(crate::mysql::MysqlDriver::connect(c)?) as Box<dyn Driver>)));
    }
    if let Some(cfg) = mssql_cfg("master") {
        add("SQL Server", cfg, Arc::new(|c| Ok(Box::new(crate::mssql::MssqlDriver::connect(c)?) as Box<dyn Driver>)));
    }
    if let Some((cfg, lib)) = informix_cfg() {
        add("Informix DRDA", cfg, Arc::new(move |c| Ok(Box::new(crate::odbc_driver::OdbcDriver::connect(c, lib.clone())?) as Box<dyn Driver>)));
    }
    if let Some((cfg, rt)) = informix_jdbc_cfg() {
        add("Informix JDBC", cfg, Arc::new(move |c| Ok(Box::new(crate::jdbc::connect(c, rt.clone())?) as Box<dyn Driver>)));
    }
    for (name, cfg, connect) in cases {
        let report = crate::probe::run(&cfg, connect, "", None);
        let steps: Vec<(&str, &str)> = report.steps.iter().map(|s| (s.id, s.status)).filter(|(id, _)| matches!(*id, "login" | "database")).collect();
        eprintln!("{name}: {steps:?} · {} · {}", report.hint, report.error.replace('\n', " · "));
        assert_eq!(steps, [("login", "ok"), ("database", "failed")], "{name}: {}", report.error);
        assert!(report.hint.starts_with("La base de datos no existe"), "{name}: {}", report.hint);
    }
}

/// Kill and requery on PostgreSQL and MySQL/MariaDB (SQL Server and Informix: mssql_reconnects,
/// informix_reconnects): a session the server ended while idle answers its next query on a new connection, in the
/// same database; ended while a read runs, the read is not repeated (an administrator stopped it on purpose) and the
/// one after works. The kill comes while the statement runs, as it does when someone stops a query: a session ended
/// between two statements leaves its FATAL/KILL notice unread, and Windows throws that away with the reset the next
/// write gets, so the guard sees an ordinary cut there (and rightly runs the new read again).
fn kill_and_requery(engine: &str, kind: DbKind, connect: &Connector, database: &str, id_sql: &str, current_db: &str, sleep_sql: &str, kill: &mut (dyn FnMut(&str) + Send)) {
    let mut g = guarded(kind, connect, "", database);
    let id = scalar(&mut g, id_sql);
    kill(&id);
    g.pretend_idle(Duration::from_secs(300));
    let t0 = Instant::now();
    let out = g.execute(id_sql, 10).unwrap_or_else(|e| panic!("{engine}: {e}"));
    eprintln!("{engine} #97: sesión terminada en el servidor y parada → {:?}; {:?}", t0.elapsed(), out.messages);
    assert_ne!(txt(&out.results[0].rows[0][0]), id, "{engine}: otra conexión");
    assert!(out.messages.iter().any(|m| m.starts_with(RECOVERED)), "{engine}: {:?}", out.messages);
    assert!(t0.elapsed() < Duration::from_secs(2), "{engine}");
    assert_eq!(scalar(&mut g, current_db).trim(), database, "{engine}: misma base");
    let id = scalar(&mut g, id_sql);
    let t0 = Instant::now();
    let e = std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(Duration::from_millis(700));
            kill(&id);
        });
        g.execute(sleep_sql, 10).unwrap_err().to_string()
    });
    eprintln!("{engine} #97: sesión terminada mientras corría la sentencia → {:?}; {e}", t0.elapsed());
    assert!(e.starts_with("CONN_RESET:"), "{engine}: {e}");
    assert!(t0.elapsed() < Duration::from_secs(5), "{engine}: la sentencia no se repite");
    assert_ne!(scalar(&mut g, id_sql), id, "{engine}: la siguiente, en otra conexión");
}

#[test]
fn pg_kill_and_requery() {
    let Some(cfg) = pg_cfg() else { return };
    let mut admin = crate::postgres::PostgresDriver::connect(cfg.clone()).unwrap();
    let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::postgres::PostgresDriver::connect(cfg.clone())?) as Box<dyn Driver>) });
    let mut kill = |pid: &str| {
        admin.execute(&format!("SELECT pg_terminate_backend({pid})"), 10).unwrap();
        std::thread::sleep(Duration::from_millis(300));
    };
    kill_and_requery("PostgreSQL", DbKind::Postgres, &connect, "celer", "SELECT pg_backend_pid()::text", "SELECT current_database()", "SELECT pg_sleep(6)", &mut kill);
}

#[test]
fn mysql_kill_and_requery() {
    let Some(cfg) = mysql_cfg() else { return };
    let mut admin = crate::mysql::MysqlDriver::connect(cfg.clone()).unwrap();
    let connect: Connector = Arc::new(move || -> anyhow::Result<Box<dyn Driver>> { Ok(Box::new(crate::mysql::MysqlDriver::connect(cfg.clone())?) as Box<dyn Driver>) });
    let mut kill = |id: &str| {
        admin.execute(&format!("KILL {id}"), 10).unwrap();
        std::thread::sleep(Duration::from_millis(300));
    };
    kill_and_requery("MySQL/MariaDB", DbKind::Mysql, &connect, "shop", "SELECT CONNECTION_ID()", "SELECT DATABASE()", "SELECT SLEEP(6)", &mut kill);
}

/// Closing a console with a result still open (a big SELECT read in part) drops its ODBC statement before the
/// connection it belongs to: the other way round freed a statement handle the driver had already released with the
/// connection (a crash on Windows when tabs were closed after a large query).
#[test]
fn odbc_open_result_is_freed_before_its_connection() {
    let mut cases: Vec<(&str, ConnConfig, String, &str)> = vec![];
    if let Some((cfg, lib)) = informix_cfg() {
        cases.push(("DRDA", cfg, lib, "SELECT a.tabname, b.tabname FROM systables a, systables b"));
    }
    if let Ok(s) = std::env::var("CELER_ODBC_TEST") {
        let cfg = ConnConfig { kind: DbKind::Odbc, odbc_conn_str: s, ..Default::default() };
        cases.push(("ODBC", cfg, crate::odbc::system_manager().into(), "SELECT g, md5(g::text) FROM generate_series(1, 200000) g"));
    }
    for (via, cfg, lib, sql) in cases {
        for i in 0..40 {
            let mut d = crate::odbc_driver::OdbcDriver::connect(cfg.clone(), lib.clone()).unwrap_or_else(|e| panic!("{via}: {e}"));
            let out = d.execute(sql, 200).unwrap_or_else(|e| panic!("{via}: {e}"));
            assert!(out.results[0].has_more, "{via}: the result must still be open when the console closes");
            if i % 2 == 1 {
                d.fetch(500).unwrap();
            }
            drop(d);
        }
        eprintln!("{via}: 40 consoles closed with an open result");
    }
}

// ───────────────────────────────────────────────────────────────── a runtime error inside a result (#129)

/// A statement whose error is raised while its rows are read (a division by zero, a failed conversion or a
/// subquery with two rows, on a late row) fails: in the first page or a later one, never as a shorter result, and
/// an export of it fails and leaves no file. The session still answers `probe` afterwards.
fn assert_mid_result_error(engine: &str, kind: DbKind, d: &mut dyn Driver, sql: &str, probe: &str) {
    let failed = match d.execute(sql, 10) {
        Err(e) => e.to_string(),
        Ok(out) => {
            let mut rows = out.results.iter().map(|r| r.rows.len()).sum::<usize>();
            let mut more = out.results.iter().any(|r| r.has_more);
            loop {
                assert!(more, "{engine}: the error was lost, the statement ended OK with {rows} rows");
                match d.fetch(100) {
                    Ok(f) => {
                        rows += f.rows.len();
                        more = f.has_more;
                    }
                    Err(e) => break e.to_string(),
                }
            }
        }
    };
    assert!(!failed.is_empty(), "{engine}: an empty error");
    eprintln!("{engine}: {}", failed.lines().next().unwrap_or(""));
    assert!(!scalar(d, probe).is_empty(), "{engine}: the session after the error");
    let dir = std::env::temp_dir().join(format!("celer-midresult-{}-{}", engine.replace(['/', ' '], "_"), std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for format in ["csv", "xlsx"] {
        let path = dir.join(format!("fallo.{format}"));
        let o = crate::export::ExportOptions { format: format.into(), path: path.to_string_lossy().into(), ..Default::default() };
        let r = crate::export::export(d, sql, &o, kind, &|_| {}, &|| false);
        assert!(r.is_err(), "{engine} {format}: the export reported success ({:?} rows)", r.ok());
        assert!(!path.exists() && !dir.join(format!("fallo.{format}.partial")).exists(), "{engine} {format}: a file was left");
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!scalar(d, probe).is_empty(), "{engine}: the session after the failed export");
}

#[test]
fn mid_result_error_mssql() {
    let Some(mut d) = mssql("tempdb") else { return };
    let late = |row: u32| format!("SELECT CAST(CASE WHEN n = {row} THEN 'x' ELSE CAST(n AS varchar(10)) END AS int) AS n FROM (SELECT TOP 8000 ROW_NUMBER() OVER (ORDER BY (SELECT NULL)) n FROM sys.all_objects a CROSS JOIN sys.all_objects b) s");
    assert_mid_result_error("SQL Server (first page)", DbKind::Mssql, &mut d, &late(3), "SELECT 1");
    assert_mid_result_error("SQL Server (later page)", DbKind::Mssql, &mut d, &late(7001), "SELECT 1");
    assert_mid_result_error("SQL Server (divide by zero)", DbKind::Mssql, &mut d, "SELECT 10 / (n - 600) AS q FROM (SELECT TOP 800 ROW_NUMBER() OVER (ORDER BY (SELECT NULL)) n FROM sys.all_objects) s", "SELECT 1");
}

#[test]
fn mid_result_error_postgres() {
    let Some(cfg) = pg_cfg() else { return };
    let mut d = crate::postgres::PostgresDriver::connect(cfg).expect("conexión PostgreSQL");
    assert_mid_result_error("PostgreSQL (first page)", DbKind::Postgres, &mut d, "SELECT 10 / (n - 3) AS q FROM generate_series(1, 8000) n", "SELECT 1");
    assert_mid_result_error("PostgreSQL (later page)", DbKind::Postgres, &mut d, "SELECT 10 / (n - 7001) AS q FROM generate_series(1, 8000) n", "SELECT 1");
    assert_mid_result_error("PostgreSQL (conversion)", DbKind::Postgres, &mut d, "SELECT CASE WHEN n = 6000 THEN 'x' ELSE n::text END::int AS q FROM generate_series(1, 8000) n", "SELECT 1");
}

/// MySQL, and MariaDB in the second run of dev/wsl/engines.sh (it runs the tests named "mysql").
#[test]
fn mid_result_error_mysql() {
    let Some(cfg) = mysql_cfg() else { return };
    let mut d = crate::mysql::MysqlDriver::connect(cfg).expect("conexión MySQL / MariaDB");
    let engine = if d.server_info().unwrap_or_default().contains("MariaDB") { "MariaDB" } else { "MySQL" };
    // A scalar subquery that finds two rows on one row: error 1242 (division by zero is NULL in MySQL).
    let sql = |row: u32| format!("WITH RECURSIVE s(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM s WHERE n < 900) SELECT n, (SELECT 1 FROM (SELECT 1 AS a UNION ALL SELECT 2) x WHERE s.n = {row}) AS q FROM s");
    assert_mid_result_error(&format!("{engine} (first page)"), DbKind::Mysql, &mut d, &sql(3), "SELECT 1");
    assert_mid_result_error(&format!("{engine} (later page)"), DbKind::Mysql, &mut d, &sql(700), "SELECT 1");
}

#[test]
fn mid_result_error_sqlite() {
    let cfg = ConnConfig { kind: DbKind::Sqlite, file_path: ":memory:".into(), ..Default::default() };
    let mut d = crate::sqlite::SqliteDriver::connect(cfg).expect("SQLite en memoria");
    let sql = |row: u32| format!("WITH RECURSIVE s(n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM s WHERE n < 8000) SELECT CASE WHEN n = {row} THEN abs(-9223372036854775807 - 1) ELSE n END AS q FROM s");
    assert_mid_result_error("SQLite (first page)", DbKind::Sqlite, &mut d, &sql(3), "SELECT 1");
    assert_mid_result_error("SQLite (later page)", DbKind::Sqlite, &mut d, &sql(7001), "SELECT 1");
}

/// Informix over DRDA and over JDBC: a division by zero on a late row of a catalog cross join.
fn informix_mid_result(via: &str, d: &mut dyn Driver) {
    let probe = "SELECT COUNT(*) FROM systables WHERE tabid = 1";
    let sql = |at: u32| format!("SELECT 10 / (a.tabid * 1000 + b.tabid - {at}) AS q FROM systables a, systables b WHERE a.tabid <= 60 AND b.tabid <= 60 ORDER BY a.tabid, b.tabid");
    assert_mid_result_error(&format!("Informix {via} (first page)"), DbKind::Informix, d, &sql(1003), probe);
    assert_mid_result_error(&format!("Informix {via} (later page)"), DbKind::Informix, d, &sql(50050), probe);
}

#[test]
fn mid_result_error_informix() {
    let Some((cfg, lib)) = informix_cfg() else { return };
    let mut d = drda_connect(lib)(cfg).expect("conexión Informix DRDA");
    informix_mid_result("DRDA", d.as_mut());
}

#[test]
fn mid_result_error_informix_jdbc() {
    let Some((cfg, rt)) = informix_jdbc_cfg() else { return };
    let mut d = jdbc_connect(rt)(cfg).expect("conexión Informix JDBC");
    informix_mid_result("JDBC", d.as_mut());
}

/// Generic ODBC (PostgreSQL through psqlODBC on the WSL engines).
#[test]
fn mid_result_error_odbc() {
    let Ok(s) = std::env::var("CELER_ODBC_TEST") else { return };
    let cfg = ConnConfig { kind: DbKind::Odbc, odbc_conn_str: s, ..Default::default() };
    let mut d = crate::odbc_driver::OdbcDriver::connect(cfg, crate::odbc::system_manager().into()).expect("conexión ODBC");
    assert_mid_result_error("ODBC (first page)", DbKind::Odbc, &mut d, "SELECT 10 / (n - 3) AS q FROM generate_series(1, 8000) n", "SELECT 1");
    assert_mid_result_error("ODBC (later page)", DbKind::Odbc, &mut d, "SELECT 10 / (n - 7001) AS q FROM generate_series(1, 8000) n", "SELECT 1");
}

// ───────────────────────────────────────────────────────────────── Excel export of dates (#224)

/// A DATE, a timestamp and a time of day exported to .xlsx land as Excel dates (not text), which the .xlsx import
/// reads back as the same values.
fn assert_xlsx_dates(engine: &str, kind: DbKind, d: &mut dyn Driver, sql: &str) {
    use crate::sheets::SheetCell;
    let path = std::env::temp_dir().join(format!("celer-xlsx-dates-{}-{}.xlsx", engine.replace(['/', ' '], "_"), std::process::id()));
    let o = crate::export::ExportOptions { format: "xlsx".into(), path: path.to_string_lossy().into(), ..Default::default() };
    crate::export::export(d, sql, &o, kind, &|_| {}, &|| false).unwrap_or_else(|e| panic!("{engine}: {e}"));
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    use calamine::Reader;
    let mut book: calamine::Xlsx<_> = calamine::open_workbook_from_rs(std::io::Cursor::new(bytes)).unwrap();
    let range = book.worksheet_range_at(0).unwrap().unwrap();
    let row: Vec<&calamine::Data> = range.rows().nth(1).unwrap().iter().collect();
    assert!(row.iter().all(|c| matches!(c, calamine::Data::DateTime(_))), "{engine}: {row:?}");
    let typed: Vec<SheetCell> = row.iter().map(|c| crate::sheets::typed(c)).collect();
    assert_eq!(
        typed,
        [SheetCell::Date { d: "2024-03-15".into() }, SheetCell::Date { d: "2024-03-15 10:20:30".into() }, SheetCell::Time { t: "06:30:00".into() }],
        "{engine}"
    );
    eprintln!("{engine}: fechas de Excel {typed:?}");
}

#[test]
fn xlsx_dates_postgres() {
    let Some(cfg) = pg_cfg() else { return };
    let mut d = crate::postgres::PostgresDriver::connect(cfg).expect("conexión PostgreSQL");
    assert_xlsx_dates("PostgreSQL", DbKind::Postgres, &mut d, "SELECT DATE '2024-03-15' AS d, TIMESTAMP '2024-03-15 10:20:30' AS ts, TIME '06:30:00' AS tm");
}

/// MySQL, and MariaDB in the second run of dev/wsl/engines.sh (it runs the tests named "mysql").
#[test]
fn xlsx_dates_mysql() {
    let Some(cfg) = mysql_cfg() else { return };
    let mut d = crate::mysql::MysqlDriver::connect(cfg).expect("conexión MySQL / MariaDB");
    let engine = if d.server_info().unwrap_or_default().contains("MariaDB") { "MariaDB" } else { "MySQL" };
    assert_xlsx_dates(engine, DbKind::Mysql, &mut d, "SELECT CAST('2024-03-15' AS DATE) AS d, CAST('2024-03-15 10:20:30' AS DATETIME) AS ts, CAST('06:30:00' AS TIME) AS tm");
}

#[test]
fn xlsx_dates_mssql() {
    let Some(mut d) = mssql("tempdb") else { return };
    assert_xlsx_dates(
        "SQL Server",
        DbKind::Mssql,
        &mut d,
        "SELECT CAST('2024-03-15' AS date) AS d, CAST('2024-03-15T10:20:30' AS datetime2(0)) AS ts, CAST('06:30:00' AS time(0)) AS tm",
    );
}

const INFORMIX_XLSX_DATES: &str = "SELECT MDY(3, 15, 2024) AS d, DATETIME(2024-03-15 10:20:30) YEAR TO SECOND AS ts, \
    DATETIME(06:30:00) HOUR TO SECOND AS tm FROM systables WHERE tabid = 1";

#[test]
fn xlsx_dates_informix() {
    let Some((cfg, lib)) = informix_cfg() else { return };
    let mut d = drda_connect(lib)(cfg).expect("conexión Informix DRDA");
    assert_xlsx_dates("Informix DRDA", DbKind::Informix, d.as_mut(), INFORMIX_XLSX_DATES);
}

#[test]
fn xlsx_dates_informix_jdbc() {
    let Some((cfg, rt)) = informix_jdbc_cfg() else { return };
    let mut d = jdbc_connect(rt)(cfg).expect("conexión Informix JDBC");
    assert_xlsx_dates("Informix JDBC", DbKind::Informix, d.as_mut(), INFORMIX_XLSX_DATES);
}

#[test]
fn xlsx_dates_sqlite() {
    let cfg = ConnConfig { kind: DbKind::Sqlite, file_path: ":memory:".into(), ..Default::default() };
    let mut d = crate::sqlite::SqliteDriver::connect(cfg).expect("SQLite en memoria");
    d.execute("CREATE TABLE t (d DATE, ts DATETIME, tm TIME); INSERT INTO t VALUES ('2024-03-15', '2024-03-15 10:20:30', '06:30:00')", 10).unwrap();
    assert_xlsx_dates("SQLite", DbKind::Sqlite, &mut d, "SELECT * FROM t");
}

/// Generic ODBC (PostgreSQL through psqlODBC on the WSL engines).
#[test]
fn xlsx_dates_odbc() {
    let Ok(s) = std::env::var("CELER_ODBC_TEST") else { return };
    let cfg = ConnConfig { kind: DbKind::Odbc, odbc_conn_str: s, ..Default::default() };
    let mut d = crate::odbc_driver::OdbcDriver::connect(cfg, crate::odbc::system_manager().into()).expect("conexión ODBC");
    assert_xlsx_dates("ODBC", DbKind::Odbc, &mut d, "SELECT DATE '2024-03-15' AS d, TIMESTAMP '2024-03-15 10:20:30' AS ts, TIME '06:30:00' AS tm");
}

// ───────────────────────────────────────────────────────────────── Informix types over DRDA and JDBC (#160)

/// What each Informix driver returns for the types where DRDA and JDBC differ (documented in docs/DRIVERS.md,
/// "Informix types over DRDA"): a floating DECIMAL(p), DATETIME fractions and HOUR TO MINUTE, BOOLEAN.
fn informix_type_row(via: &str, d: &mut dyn Driver) -> (Vec<crate::model::ColumnInfo>, Vec<String>) {
    d.execute("DROP TABLE IF EXISTS celer_types160", 10).unwrap();
    d.execute("CREATE TABLE celer_types160 (f DECIMAL(32), e DECIMAL(32,9), fr DATETIME YEAR TO FRACTION(3), hm DATETIME HOUR TO MINUTE, b BOOLEAN)", 10).unwrap();
    d.execute("INSERT INTO celer_types160 VALUES (12345678901234567890.123456789, 12345678901234567890.123456789, DATETIME(2024-01-15 10:30:15.123) YEAR TO FRACTION(3), DATETIME(10:30) HOUR TO MINUTE, 't')", 10).unwrap();
    let (cols, rows) = all_rows(d, "SELECT f, e, fr, hm, b FROM celer_types160");
    d.execute("DROP TABLE celer_types160", 10).unwrap();
    let got: Vec<String> = rows[0].iter().map(txt).collect();
    eprintln!("Informix {via}: {:?} {got:?}", cols.iter().map(|c| c.type_name.as_str()).collect::<Vec<_>>());
    (cols, got)
}

#[test]
fn informix_types_drda_and_jdbc() {
    let names = |cols: &[crate::model::ColumnInfo]| cols.iter().map(|c| c.type_name.clone()).collect::<Vec<_>>();
    if let Some((cfg, lib)) = informix_cfg() {
        let mut d = drda_connect(lib)(cfg).expect("conexión Informix DRDA");
        let (cols, got) = informix_type_row("DRDA", d.as_mut());
        // The floating DECIMAL(32) arrives as a DOUBLE: about 15 significant digits.
        assert_eq!(names(&cols), ["double", "decimal", "timestamp", "time", "smallint"]);
        assert_eq!(got, ["12345678901234567000", "12345678901234567890.123456789", "2024-01-15 10:30:15.123000", "10:30:00", "1"]);
    }
    if let Some((cfg, rt)) = informix_jdbc_cfg() {
        let mut d = jdbc_connect(rt)(cfg).expect("conexión Informix JDBC");
        let (cols, got) = informix_type_row("JDBC", d.as_mut());
        assert_eq!(names(&cols), ["decimal", "decimal", "datetime year to fraction(3)", "datetime hour to minute", "boolean"]);
        assert_eq!(got, ["12345678901234567890.123456789", "12345678901234567890.123456789", "2024-01-15 10:30:15.123", "10:30", "true"]);
    }
}

/// `onmode -l` as a DBA does it: through sysadmin's task(), or in the container.
fn informix_switch_log(admin: &mut dyn Driver) {
    let switched = admin.execute("EXECUTE FUNCTION task('onmode', 'l')", 10).is_ok()
        || std::env::var("CELER_INFORMIX_CONTAINER")
            .is_ok_and(|c| Command::new("docker").args(["exec", c.as_str(), "bash", "-lc", "onmode -l"]).status().is_ok_and(|s| s.success()));
    assert!(switched, "no se pudo cambiar de log lógico (sysadmin:task ni onmode en el contenedor)");
}

/// The server sessions of the connections this run opened for history reads (#216): once their read has returned,
/// none of them should still hold a CDC session.
static OWN_CDC_SIDS: std::sync::Mutex<Vec<i64>> = std::sync::Mutex::new(Vec::new());

/// A connection for a history read, its server session noted (see `informix_end_abandoned_cdc`).
fn own_cdc_conn(c: crate::jdbc::JdbcConn) -> crate::jdbc::JdbcConn {
    use crate::odbc_driver::Link;
    if let Some(sid) = c.query_all("SELECT DBINFO('sessionid') FROM systables WHERE tabid = 1").ok().and_then(|r| r.first().and_then(|r| r.first()).map(txt)) {
        if let Ok(sid) = sid.trim().parse() {
            OWN_CDC_SIDS.lock().unwrap().push(sid);
        }
    }
    c
}

/// A session older than this that still holds a CDC session is abandoned: no read of the app lasts that long
/// (rowhistory's MAX_READ, 120 s, then the close and full row logging off), and each read opens its own connection.
const CDC_ABANDONED_AFTER: i64 = 240;

/// The SQL sessions that hold a CDC session on the server (`onstat -g cdc` in the container); empty without one.
fn informix_cdc_holders() -> Vec<i64> {
    let Ok(container) = std::env::var("CELER_INFORMIX_CONTAINER") else { return Vec::new() };
    let Ok(out) = Command::new("docker").args(["exec", container.as_str(), "bash", "-lc", "onstat -g cdc"]).output() else { return Vec::new() };
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.trim().strip_prefix("Associated SQL session id:")).filter_map(|v| v.trim().parse().ok()).collect()
}

/// Ends, as a DBA would (`onmode -z`), the sessions left holding a CDC session by reads whose close the server never
/// answered: the server's CDC reader stays stuck behind them, and a log switch alone does not move it (#216). Only
/// this run's own read connections, once their read returned, and sessions of anyone older than any read lasts
/// (`CDC_ABANDONED_AFTER`): a read still running elsewhere (an app slot, another run) is never touched. What it ended.
fn informix_end_abandoned_cdc(admin: &mut dyn Driver) -> Vec<i64> {
    let holders = informix_cdc_holders();
    if holders.is_empty() {
        return Vec::new();
    }
    let list = holders.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
    let old: Vec<i64> = try_rows(admin, &format!("SELECT sid FROM sysmaster:syssessions WHERE sid IN ({list}) AND connected < DBINFO('utc_current') - {CDC_ABANDONED_AFTER}"))
        .unwrap_or_default()
        .iter()
        .filter_map(|r| r.first().map(txt).and_then(|v| v.trim().parse().ok()))
        .collect();
    let own = OWN_CDC_SIDS.lock().unwrap().clone();
    let ended: Vec<i64> = holders
        .into_iter()
        .filter(|sid| own.contains(sid) || old.contains(sid))
        .filter(|sid| admin.execute(&format!("EXECUTE FUNCTION task('onmode', 'z', '{sid}')"), 10).is_ok())
        .collect();
    if !ended.is_empty() {
        println!("Informix: sesiones que seguían con una sesión CDC abandonada, terminadas con onmode -z: {ended:?}");
    }
    ended
}

/// Restarts the Informix container and waits for it to answer again.
fn informix_restart(container: &str) {
    assert!(Command::new("docker").args(["restart", container]).status().is_ok_and(|s| s.success()), "no se pudo reiniciar el contenedor de Informix");
    informix_wait_up(container);
}

/// Waits for the Informix container to answer again after a (re)start.
fn informix_wait_up(container: &str) {
    let up = (0..80).any(|_| {
        let ok = Command::new("docker")
            .args(["exec", container, "bash", "-lc", "echo 'SELECT COUNT(*) FROM systables' | dbaccess sysmaster -"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            std::thread::sleep(Duration::from_secs(3));
        }
        ok
    });
    assert!(up, "Informix no volvió a arrancar tras reiniciarlo");
}

/// Waits (up to three minutes) for the sysadmin scheduler's start-up sensors (mon_sysenv, mon_config_startup) to have
/// run since the server started: about 90 s after a start they write a burst of sysadmin transactions to the log, and a
/// CDC read that meets those records while they are being written stops there for minutes (measured on Informix 15:
/// every read after it is partial, the CI failure of #206). A history test started right after a start (a new container,
/// or the restart above) would race with them.
fn informix_wait_startup_tasks(cfg: &ConnConfig, rt: &crate::jdbc::Runtime) {
    let Ok(mut d) = jdbc_connect(rt.clone())(cfg.clone()) else { return };
    const DONE: &str = "SELECT (SELECT COUNT(*) FROM sysadmin:ph_run r, sysadmin:ph_task t WHERE r.run_task_id = t.tk_id \
        AND t.tk_name = 'mon_config_startup' AND r.run_time >= DBINFO('utc_to_datetime', b.sh_boottime)), \
        DBINFO('utc_current') - b.sh_boottime FROM sysmaster:sysshmvals b";
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(180) {
        let Ok(rows) = try_rows(&mut *d, DONE) else { return };
        let n = |i: usize| rows.first().and_then(|r| r.get(i)).map(txt).and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(0);
        // Ran since the start, or a server up long enough that it has (a scheduler that does not run them).
        if n(0) > 0 || n(1) > 180 {
            if t0.elapsed() > Duration::from_secs(1) {
                println!("Informix: tareas de arranque del servidor terminadas tras esperar {:?}", t0.elapsed());
            }
            return;
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

/// Whether the server's CDC reader reads a short history whole: one row inserted into a new table, in a log of its own,
/// read back (with full row logging on only for the read) as one insert and nothing partial. Err: what came back.
fn informix_cdc_reader_works(cfg: &ConnConfig, rt: &crate::jdbc::Runtime) -> Result<(), String> {
    informix_cdc_short_read(cfg, rt, "rh_probe", true)
}

/// The probe's read; without `switch_after` its changes stay in the current log, so the read meets that log's tail and
/// leaves the server's reader stopped there, as an earlier read can (CELER_INFORMIX_STALE_READER, #216).
fn informix_cdc_short_read(cfg: &ConnConfig, rt: &crate::jdbc::Runtime, table: &str, switch_after: bool) -> Result<(), String> {
    use crate::rowhistory::{self, KeyPart, Request};
    let mut d = jdbc_connect(rt.clone())(cfg.clone()).map_err(|e| e.to_string())?;
    let mut admin_cfg = cfg.clone();
    admin_cfg.database = "sysadmin".into();
    let mut admin = crate::jdbc::connect(admin_cfg, rt.clone()).map_err(|e| e.to_string())?;
    let db = d.current_database().map_err(|e| e.to_string())?;
    if !try_rows(&mut *d, "SELECT 1 FROM sysmaster:sysdatabases WHERE name = 'syscdcv1'").is_ok_and(|r| !r.is_empty()) {
        return Ok(()); // nothing to read with: the test says so itself
    }
    let _ = d.execute(&format!("EXECUTE FUNCTION syscdcv1:informix.cdc_set_fullrowlogging('{db}:{}.{table}', 0)", cfg.user), 10);
    d.execute(&format!("DROP TABLE IF EXISTS {table}"), 10).map_err(|e| e.to_string())?;
    informix_switch_log(&mut admin);
    // The log the probe's changes go into, for the failure message.
    let log = try_rows(&mut *d, "SELECT MAX(uniqid) FROM sysmaster:syslogfil")
        .ok()
        .and_then(|r| r.first().and_then(|r| r.first()).map(txt))
        .map_or_else(|| "?".to_string(), |v| v.trim().to_string());
    d.execute(&format!("CREATE TABLE {table} (id INT PRIMARY KEY, v VARCHAR(10))"), 10).map_err(|e| e.to_string())?;
    d.execute(&format!("INSERT INTO {table} VALUES (1, 'a')"), 10).map_err(|e| e.to_string())?;
    if switch_after {
        informix_switch_log(&mut admin);
    }
    let conn = own_cdc_conn(crate::jdbc::JdbcConn::connect(cfg, rt.clone(), crate::jdbc::informix_params).map_err(|e| e.to_string())?);
    let (fresh_cfg, fresh_rt) = (cfg.clone(), rt.clone());
    let fresh = move || crate::jdbc::JdbcConn::connect(&fresh_cfg, fresh_rt.clone(), crate::jdbc::informix_params).map(own_cdc_conn);
    let endpoint = format!("{}:{}", cfg.host, cfg.port.unwrap_or(9088)).to_lowercase();
    let env = rowhistory::Env { ledger: None, fresh: &fresh, endpoint: &endpoint };
    let req = Request {
        database: db,
        owner: String::new(),
        table: table.into(),
        key: vec![KeyPart { column: "id".into(), value: "1".into() }],
        enable_full_row_logging: true,
    };
    let h = rowhistory::run(&conn, &req, false, &cfg.user, &std::sync::atomic::AtomicBool::new(false), &env).map_err(|e| e.to_string())?;
    drop(conn);
    let _ = d.execute(&format!("DROP TABLE {table}"), 10);
    let ops: Vec<&str> = h.events.iter().map(|e| e.op).collect();
    // The insert read whole, and at most the newest part of the current log (after it) not handed over yet: the
    // reader works; the history reads below wait for that part themselves.
    let tail_only = h.partial.iter().all(|p| p.contains("todavía no están disponibles"));
    if h.status == "ok" && ops == ["insert"] && tail_only && !h.stalled {
        Ok(())
    } else {
        Err(format!("log {log}: {} {ops:?} {:?}", h.status, h.partial))
    }
}

/// Rounds of the reader probe on a shared server before the test gives up (each one in logs of its own), and the pause
/// before the next one, longer each time: a reader held by another read (an app slot, another run) gets time to let go.
const READER_PROBE_ROUNDS: usize = 5;
const READER_PROBE_PAUSE: Duration = Duration::from_secs(15);

/// Makes sure the server's CDC reader reads a short history whole before the history test relies on it (#216). A
/// reader left at an earlier read's stop point is moved on as a DBA would: a log switch, and the probe again in a log
/// of its own, a bounded number of times. The server is restarted only when the run owns it (CELER_INFORMIX_KILLABLE=1
/// with CELER_INFORMIX_CONTAINER, CI's own container): never the shared WSL engines, where app slots and other runs use
/// it. A reader that still fails ends the test with every probe's log and result, never a silent pass.
fn informix_reader_ready(cfg: &ConnConfig, rt: &crate::jdbc::Runtime) {
    let killable = std::env::var("CELER_INFORMIX_KILLABLE").as_deref() == Ok("1");
    let container = std::env::var("CELER_INFORMIX_CONTAINER").ok().filter(|_| killable);
    // What an earlier run (or an app read) abandoned is ended first: the reader would stay stuck behind it.
    {
        let mut admin_cfg = cfg.clone();
        admin_cfg.database = "sysadmin".into();
        if let Ok(mut admin) = crate::jdbc::connect(admin_cfg, rt.clone()) {
            informix_end_abandoned_cdc(&mut admin);
        }
    }
    if std::env::var("CELER_INFORMIX_STALE_READER").as_deref() == Ok("1") {
        // A run that checks this recovery: the reader is left at the current log's tail first.
        let left = informix_cdc_short_read(cfg, rt, "rh_stale", false);
        println!("Informix: lector CDC dejado al final del log actual a propósito ({left:?})");
    }
    let mut tried = Vec::new();
    for round in 1..=READER_PROBE_ROUNDS {
        match informix_cdc_reader_works(cfg, rt) {
            Ok(()) => {
                if round > 1 {
                    println!("Informix: el lector CDC lee entero tras {} cambios de log ({tried:?})", round - 1);
                }
                return;
            }
            Err(why) => {
                println!("Informix: el lector CDC no lee entero un historial corto ({why}); se cambia de log y se prueba otra vez");
                tried.push(why);
                let mut admin_cfg = cfg.clone();
                admin_cfg.database = "sysadmin".into();
                if let Ok(mut admin) = crate::jdbc::connect(admin_cfg, rt.clone()) {
                    // The reader stays stuck behind a session that still holds a CDC session nobody reads (#216).
                    let ended = informix_end_abandoned_cdc(&mut admin);
                    if !ended.is_empty() {
                        tried.push(format!("sesiones CDC abandonadas terminadas: {ended:?}"));
                    }
                    informix_switch_log(&mut admin);
                }
                if round < READER_PROBE_ROUNDS {
                    std::thread::sleep(READER_PROBE_PAUSE * round as u32);
                }
            }
        }
    }
    let Some(container) = container else {
        panic!(
            "el lector CDC del servidor no lee entero un historial corto tras {READER_PROBE_ROUNDS} intentos, cada uno en un log nuevo: {tried:?}; \
             sesiones SQL con una sesión CDC ahora: {:?}. El servidor es compartido: no se reinicia (solo con CELER_INFORMIX_KILLABLE=1 y CELER_INFORMIX_CONTAINER)",
            informix_cdc_holders()
        );
    };
    println!("Informix: el lector CDC sigue sin leer entero ({tried:?}); se reinicia {container}, que es de esta ejecución");
    informix_restart(&container);
    informix_wait_startup_tasks(cfg, rt);
    if let Err(why) = informix_cdc_reader_works(cfg, rt) {
        tried.push(why);
        panic!("el lector CDC del servidor no lee entero un historial corto ni tras reiniciar {container}: {tried:?}");
    }
}

/// «Historial de la fila» over JDBC (rowhistory.rs): a row inserted and updated three times, another inserted and
/// deleted, read back from the logical logs through the CDC API, with full row logging turned on only for the read.
/// The preconditions that stop it (no log, RAW table, no key, read-only) answer with their reason.
#[test]
fn informix_jdbc_row_history() {
    use crate::rowhistory::{self, KeyPart, Request};
    use std::sync::atomic::AtomicBool;
    let Some((cfg, rt)) = informix_jdbc_cfg() else { return };
    // The probe's rounds on a busy shared server (up to about seven minutes) and the test itself.
    let _guard = watchdog("historial de la fila", 1020);
    // The server's CDC reader keeps what earlier reads left (it stops for good where a read met the tail of a log, and
    // after errors on the records of dropped tables: measured), which the app reports as partial. A test needs a
    // reader that works: a short history is read first, and a reader that does not give it whole is moved on with log
    // switches; only a server the run owns is ever restarted (#206, #216, `informix_reader_ready`). Either way the
    // server's own start-up tasks go first (see `informix_wait_startup_tasks`).
    informix_wait_startup_tasks(&cfg, &rt);
    informix_reader_ready(&cfg, &rt);
    let mut d = jdbc_connect(rt.clone())(cfg.clone()).expect("conexión Informix por JDBC");
    let db = d.current_database().unwrap();
    // A run cut short (the watchdog) may have left full row logging on, which forbids the DROP.
    let _ = d.execute(&format!("EXECUTE FUNCTION syscdcv1:informix.cdc_set_fullrowlogging('{db}:{}.rh_t', 0)", cfg.user), 10);
    // The server's CDC reader sees a log only up to where an earlier read of it stopped at the tail (measured), so the
    // changes go into a log nobody has read yet (a switch before they are made) and are completed by another switch
    // (after), as a DBA would do both.
    let mut admin_cfg = cfg.clone();
    admin_cfg.database = "sysadmin".into();
    let admin = std::cell::RefCell::new(crate::jdbc::connect(admin_cfg, rt.clone()).expect("conexión a sysadmin por JDBC"));
    let switch_log = || informix_switch_log(&mut *admin.borrow_mut());
    // Dropping a table and creating another reuses its partition number, and the CDC API fails on the log records of
    // the dropped one (-83800) when a read covers them, which leaves its server-side reader stuck for the next run
    // (measured). So the old table is dropped, the log switched, and only then the new one created: the read starts
    // in a log after the drop.
    for sql in ["DROP TABLE IF EXISTS rh_t", "DROP TABLE IF EXISTS rh_raw", "DROP TABLE IF EXISTS rh_fill", "DROP TABLE IF EXISTS rh_fix"] {
        d.execute(sql, 10).unwrap_or_else(|e| panic!("{sql}\n→ {e}"));
    }
    switch_log();
    d.execute("CREATE TABLE rh_t (id INT PRIMARY KEY, nombre VARCHAR(40), qty INT, precio DECIMAL(10,2), momento DATETIME YEAR TO SECOND, notas TEXT)", 10).unwrap();
    d.execute("CREATE TABLE rh_fix (id INT PRIMARY KEY, q INT, d DECIMAL(8,2), v DATETIME YEAR TO SECOND)", 10).unwrap();
    let id1 = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() % 2_000_000_000).to_string();
    let id2 = (id1.parse::<u64>().unwrap() + 1).to_string();
    let id3 = (id1.parse::<u64>().unwrap() + 2).to_string();
    let (id4, id5) = ((id1.parse::<u64>().unwrap() + 3).to_string(), (id1.parse::<u64>().unwrap() + 4).to_string());
    for sql in [
        format!("INSERT INTO rh_t (id, nombre, qty, precio, momento) VALUES ({id1}, 'alfa', 10, 1.50, DATETIME(2024-03-15 10:20:30) YEAR TO SECOND)"),
        format!("INSERT INTO rh_t (id, nombre, qty, precio) VALUES ({id2}, 'beta', 20, 2.50)"),
        format!("INSERT INTO rh_t (id, nombre, qty, precio, momento) VALUES ({id3}, 'gamma', 5, 0.25, DATETIME(2024-02-29 23:59:59) YEAR TO SECOND)"),
        format!("UPDATE rh_t SET qty = 11 WHERE id = {id1}"),
        format!("UPDATE rh_t SET nombre = 'alfa-2', precio = 1.75 WHERE id = {id1}"),
        format!("UPDATE rh_t SET qty = 12, momento = NULL WHERE id = {id1}"),
        format!("DELETE FROM rh_t WHERE id = {id2}"),
        // A key moved away: the old key's history ends with that update, and nothing is missing.
        format!("INSERT INTO rh_t (id, nombre, qty, precio) VALUES ({id4}, 'delta', 4, 4.00)"),
        format!("UPDATE rh_t SET id = {id5} WHERE id = {id4}"),
        // Fixed-length columns only: the server logs these updates as partial records, not as full images.
        format!("INSERT INTO rh_fix VALUES ({id1}, 10, 1.00, DATETIME(2024-02-29 23:59:59) YEAR TO SECOND)"),
        format!("UPDATE rh_fix SET q = 20, d = 2.00 WHERE id = {id1}"),
        format!("UPDATE rh_fix SET q = 30, d = 3.00 WHERE id = {id1}"),
        "CREATE RAW TABLE rh_raw (id INT)".to_string(),
        // The CDC API reads complete log pages only: a busy server fills them, this one is idle, so the log is pushed
        // past the changes above with some logged traffic.
        "CREATE TABLE rh_fill (c CHAR(1500))".to_string(),
        "INSERT INTO rh_fill SELECT FIRST 60 'x' FROM systables".to_string(),
        "DROP TABLE rh_fill".to_string(),
    ] {
        d.execute(&sql, 10).unwrap_or_else(|e| panic!("{sql}\n→ {e}"));
    }
    switch_log();
    let rt2 = rt.clone();
    let rt3 = rt.clone();
    // Each read opens its own connection, as the app's do (rowhistory::read): a CDC session the server never closed
    // (a cdc_deactivatesess it did not answer) stays on its connection, and another session there is refused (-83715).
    let open = || own_cdc_conn(crate::jdbc::JdbcConn::connect(&cfg, rt.clone(), crate::jdbc::informix_params).expect("conexión para el historial"));
    let stop = AtomicBool::new(false);
    let request =|database: &str, table: &str, id: Option<&str>, enable: bool| Request {
        database: database.into(),
        owner: String::new(),
        table: table.into(),
        key: id.map(|v| vec![KeyPart { column: "id".into(), value: v.into() }]).unwrap_or_default(),
        enable_full_row_logging: enable,
    };
    let (fresh_cfg, fresh_rt) = (cfg.clone(), rt2);
    let fresh = move || crate::jdbc::JdbcConn::connect(&fresh_cfg, fresh_rt.clone(), crate::jdbc::informix_params).map(own_cdc_conn);
    let endpoint = format!("{}:{}", cfg.host, cfg.port.unwrap_or(9088)).to_lowercase();
    let env = rowhistory::Env { ledger: None, fresh: &fresh, endpoint: &endpoint };
    let run = |req: &Request, read_only: bool| rowhistory::run(&open(), req, read_only, &cfg.user, &stop, &env);
    let ask = |table: &str, id: &str, enable: bool| {
        // A reader that stops answering is moved on as a DBA would, with a log switch, and the read asked again (#216):
        // the shared server is never restarted. Still stuck after that, it is a failure of this test only, said as
        // such with every attempt, not a hang that kills the suite.
        let mut tried = Vec::new();
        let h = loop {
            let h = run(&request(&db, table, Some(id), enable), false).unwrap_or_else(|e| panic!("historial de {table} {id}: {e}"));
            if !h.stalled {
                break h;
            }
            tried.push(h.partial);
            assert!(tried.len() < READER_PROBE_ROUNDS, "el lector CDC del servidor no responde (historial de {table} {id}), ni tras cambiar de log: {tried:?}");
            println!("Informix: el lector CDC no responde (historial de {table} {id}: {:?}); se cambia de log y se lee otra vez", tried.last());
            informix_end_abandoned_cdc(&mut *admin.borrow_mut());
            switch_log();
            std::thread::sleep(READER_PROBE_PAUSE * tried.len() as u32);
        };
        // A history that cannot be read at all says why, and that is not what these reads expect.
        assert!(h.status != "unavailable" || table == "rh_raw" || h.reason.contains("syscdcv1"), "historial de {table} {id}: {h:?}");
        // Full row logging the server would not let the read turn off (its capture still winding down on a busy
        // reader) is said as left on, with the command: run as a DBA would, so the next read starts from the state it
        // expects. Not for the stopped read, whose own turning off is what is checked (#216).
        if let (Some(left), false) = (&h.left_on, stop.load(std::sync::atomic::Ordering::Relaxed)) {
            println!("Informix: full row logging quedó activado tras el historial de {table} {id} ({}); se desactiva: {}", left.reason, left.command);
            let off = (0..15).any(|_| {
                let ok = try_rows(&mut *admin.borrow_mut(), &left.command).is_ok_and(|r| r.first().and_then(|r| r.first()).map(txt).is_some_and(|v| v.trim() == "0"));
                if !ok {
                    std::thread::sleep(Duration::from_secs(4));
                }
                ok
            });
            assert!(off, "full row logging sigue activado en {table} tras un minuto: {left:?}");
        }
        h
    };
    let raw = ask("rh_raw", "1", true);
    assert!(raw.status == "unavailable" && raw.reason.contains("RAW"), "{raw:?}");
    let no_key = run(&request(&db, "rh_t", None, true), false).unwrap();
    assert!(no_key.reason.contains("clave primaria"), "{no_key:?}");

    let first = ask("rh_t", &id1, false);
    if first.status == "unavailable" && first.reason.contains("syscdcv1") {
        println!("Historial de la fila: el servidor no tiene syscdcv1 ({}): solo se comprueba que lo dice", first.reason);
        return;
    }
    assert_eq!(first.status, "needsFullRowLogging", "{first:?}");
    assert!(first.reason.contains("full row logging"), "{}", first.reason);
    // The offer says what happens to the changes made before it, for this table.
    assert!(first.notes.iter().any(|n| n.contains("se leen enteros")), "{:?}", first.notes);
    let fix_offer = ask("rh_fix", &id1, false);
    assert!(fix_offer.status == "needsFullRowLogging" && fix_offer.notes.iter().any(|n| n.contains("no aparecerán")), "{fix_offer:?}");
    // A read-only connection does not change the server.
    let ro = run(&request(&db, "rh_t", Some(&id1), true), true).unwrap();
    assert!(ro.status == "unavailable" && ro.reason.contains("solo lectura"), "{ro:?}");

    // The server's reader may stop at the tail of the current log after an earlier read met it there, or not have the
    // newest part of the log ready yet (measured; the history then says so and is partial). A DBA's log switch moves
    // past both: done, and the read asked again, a few times (#206). The first full read too: a stop at the current
    // log's tail is not the wall of another log the assertions below accept (#216).
    let ask_whole = |table: &str, id: &str| {
        let mut h = ask(table, id, true);
        for _ in 0..3 {
            if !h.partial.iter().any(|p| p.contains("se detuvo en la posición") || p.contains("todavía no están disponibles")) {
                break;
            }
            println!("Informix: el lector CDC se detuvo antes del final (historial de {table} {id}: {:?}); se cambia de log y se lee otra vez", h.partial);
            switch_log();
            h = ask(table, id, true);
        }
        h
    };

    let t0 = Instant::now();
    let h = ask_whole("rh_t", &id1);
    println!(
        "Historial de la fila {} en {:?}: {:?}\n  rango {:?}\n  parcial {:?}\n  notas {:?}",
        id1,
        t0.elapsed(),
        h.events.iter().map(|e| (e.op, &e.lsn, e.time, &e.user, &e.after)).collect::<Vec<_>>(),
        h.range,
        h.partial,
        h.notes
    );
    assert_eq!(h.status, "ok", "{h:?}");
    assert_eq!(h.columns, vec!["id", "qty", "precio", "momento", "nombre"], "fixed-length columns first, as CDC sends them");
    assert_eq!(h.skipped, vec!["notas"], "TEXT is not captured");
    let s = |v: &[&str]| v.iter().map(|x| if *x == "NULL" { None } else { Some(x.to_string()) }).collect::<Vec<_>>();
    assert_eq!(h.events.iter().map(|e| e.op).collect::<Vec<_>>(), vec!["insert", "update", "update", "update"]);
    assert_eq!(h.events[0].after, Some(s(&[&id1, "10", "1.50", "2024-03-15 10:20:30", "alfa"])));
    assert_eq!(h.events[1].before, h.events[0].after);
    assert_eq!(h.events[1].after, Some(s(&[&id1, "11", "1.50", "2024-03-15 10:20:30", "alfa"])));
    assert_eq!(h.events[2].after, Some(s(&[&id1, "11", "1.75", "2024-03-15 10:20:30", "alfa-2"])));
    assert_eq!(h.events[3].after, Some(s(&[&id1, "12", "1.75", "NULL", "alfa-2"])));
    assert!(h.events.iter().all(|e| e.user.as_deref() == Some(cfg.user.as_str())), "the user of each change");
    // Four statements in autocommit: four transactions, each told apart by its commit (the records' own number is a
    // reused slot).
    let txs: std::collections::HashSet<_> = h.events.iter().map(|e| e.tx.as_str()).collect();
    assert_eq!(txs.len(), 4, "{:?}", h.events.iter().map(|e| &e.tx).collect::<Vec<_>>());
    // Cut short only by walls the shared server's reader left in logs without these changes (said as such, #216).
    let walled = |h: &rowhistory::History| h.cut_short && !h.partial.is_empty() && h.partial.iter().all(|p| p.contains("no entrega el log"));
    assert!(!h.cut_short || walled(&h), "{:?}", h.partial);
    // Inserted inside the logs on disk: complete, except for logs the server's reader does not give past a point
    // (earlier runs read them at their tail), which are said and are not the logs with these changes.
    assert!(h.partial.iter().all(|p| p.contains("no entrega el log")), "{:?}", h.partial);
    assert!(h.notes.iter().any(|n| n.contains("full row logging")), "{:?}", h.notes);
    let range = h.range.as_ref().expect("the log range");
    assert!(range.first_log > 0 && range.current_log >= range.first_log, "{range:?}");
    // Why it starts there (#217): a table created after logs still on disk names the last one filled before it.
    assert!(range.oldest_log <= range.first_log, "{range:?}");
    match range.start_reason {
        rowhistory::StartReason::CreatedAfter => {
            assert!(range.created_after_log.is_some_and(|m| m >= range.oldest_log && m < range.first_log), "{range:?}");
            assert!(h.notes.iter().any(|n| n.contains("La tabla se creó después de llenarse el log")), "{:?}", h.notes);
        }
        rowhistory::StartReason::OldestOnDisk => assert!(range.created_after_log.is_none(), "{range:?}"),
        rowhistory::StartReason::CreationReplayed => panic!("no fast recovery here: {range:?}"),
    }
    // Full row logging is off again: the next read asks for it once more.
    assert_eq!(ask("rh_t", &id1, false).status, "needsFullRowLogging");

    // A read that died with full row logging on leaves it on and its ledger entry behind (#211). A read-only
    // connection reads, leaves the server as it is and says how to turn it off; a writable one turns it off.
    {
        let full = format!("{db}:{}.rh_t", cfg.user.trim());
        let server = match try_rows(&mut *d, "SELECT DBSERVERNAME FROM systables WHERE tabid = 1").unwrap().first().and_then(|r| r.first()) {
            Some(Cell::Text(s)) => s.trim().to_string(),
            other => panic!("DBSERVERNAME: {other:?}"),
        };
        let ledger = std::env::temp_dir().join(format!("celer-rh-ledger-{}.txt", std::process::id()));
        d.execute(&format!("EXECUTE FUNCTION syscdcv1:informix.cdc_set_fullrowlogging('{full}', 1)"), 10).unwrap();
        let left_env = rowhistory::Env { ledger: Some(&ledger), fresh: &fresh, endpoint: &endpoint };
        // An entry of another server with the same DBSERVERNAME, or an old one without the address (#202), is not
        // this server's: full row logging set here (as a DBA would) stays on.
        for other in [format!("other-host:9088\t{server}\t{full}\n"), format!("{server}\t{full}\n")] {
            std::fs::write(&ledger, other).unwrap();
            let rw = rowhistory::run(&open(), &request(&db, "rh_t", Some(&id1), false), false, &cfg.user, &stop, &left_env).unwrap();
            assert!(!rw.notes.iter().any(|n| n.contains("se ha vuelto a desactivar")), "{rw:?}");
            assert_ne!(ask("rh_t", &id1, false).status, "needsFullRowLogging", "another server's entry leaves it on");
        }
        std::fs::write(&ledger, format!("{endpoint}\t{server}\t{full}\n")).unwrap();
        let ro = rowhistory::run(&open(), &request(&db, "rh_t", Some(&id1), false), true, &cfg.user, &stop, &left_env).unwrap();
        assert_eq!(ro.status, "ok", "{ro:?}");
        let left = ro.left_on.as_ref().expect("a read-only read says full row logging stays on, as a warning");
        assert!(left.reason.contains("solo lectura") && left.command.contains("cdc_set_fullrowlogging") && left.command.contains(&full), "{left:?}");
        assert!(!ro.notes.iter().any(|n| n.contains("cdc_set_fullrowlogging")), "not also as a note: {:?}", ro.notes);
        assert_ne!(ask("rh_t", &id1, false).status, "needsFullRowLogging", "a read-only connection leaves full row logging on");
        assert!(std::fs::read_to_string(&ledger).unwrap().contains(&full), "the entry stays for a writable read");
        let rw = rowhistory::run(&open(), &request(&db, "rh_t", Some(&id1), false), false, &cfg.user, &stop, &left_env).unwrap();
        assert!(rw.notes.iter().any(|n| n.contains("se ha vuelto a desactivar")) && rw.left_on.is_none(), "{rw:?}");
        assert_eq!(ask("rh_t", &id1, false).status, "needsFullRowLogging", "a writable read turns the left-over off");
        assert!(!ledger.exists(), "and forgets it");
    }

    let gone = ask_whole("rh_t", &id2);
    assert_eq!(gone.events.iter().map(|e| e.op).collect::<Vec<_>>(), vec!["insert", "delete"], "{gone:?}");
    assert_eq!(gone.events[1].before, Some(s(&[&id2, "20", "2.50", "NULL", "beta"])));
    let fix = ask_whole("rh_fix", &id1);
    // The two updates are logged as partial records the CDC API does not send: the history must not pass as complete.
    assert_eq!(fix.events.iter().map(|e| e.op).collect::<Vec<_>>(), vec!["insert"], "{fix:?}");
    assert!(fix.partial.iter().any(|p| p.contains("Faltan cambios") && p.contains("q, d")), "{:?}", fix.partial);
    assert!(fix.partial.iter().any(|p| p.contains("longitud fija")), "{:?}", fix.partial);
    // A row whose history is complete (with a DATETIME and a VARCHAR) is not flagged.
    let whole = ask_whole("rh_t", &id3);
    assert!(whole.events.len() == 1 && whole.partial.iter().all(|p| p.contains("no entrega el log")), "{whole:?}");
    assert!(!whole.cut_short || walled(&whole), "{whole:?}");
    let moved = ask_whole("rh_t", &id4);
    assert_eq!(moved.events.iter().map(|e| e.op).collect::<Vec<_>>(), vec!["insert", "update"], "{moved:?}");
    assert!(moved.partial.iter().all(|p| p.contains("no entrega el log")), "the key moved away is not a missing change: {:?}", moved.partial);
    let moved_in = ask_whole("rh_t", &id5);
    assert!(moved_in.partial.iter().any(|p| p.contains("clave primaria") && p.contains(&id4)), "{:?}", moved_in.partial);
    assert!(!moved_in.partial.iter().any(|p| p.contains("Faltan cambios")), "{:?}", moved_in.partial);
    // A key with no change in the logs: nothing invented, and said to be partial.
    let none = ask_whole("rh_t", "99");
    assert!(none.events.is_empty() && !none.partial.is_empty(), "{none:?}");
    // Behind a wall it cannot say there was none: cut short, and no «Ningún cambio».
    assert!(if walled(&none) { !none.partial.iter().any(|p| p.contains("Ningún cambio")) } else { !none.cut_short && none.partial.iter().any(|p| p.contains("Ningún cambio")) }, "{none:?}");
    // A read stopped before it read anything: partial, cut short, and it claims nothing about the row; full row
    // logging goes off again all the same. It is off before it (`ask` saw to that).
    assert_eq!(ask("rh_t", &id1, false).status, "needsFullRowLogging", "full row logging is off before the stopped read");
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let stopped = ask("rh_t", &id1, true);
    stop.store(false, std::sync::atomic::Ordering::Relaxed);
    assert!(stopped.status == "ok" && stopped.cut_short && stopped.events.is_empty(), "{stopped:?}");
    assert!(stopped.partial.iter().any(|p| p.contains("Lectura cancelada")), "{:?}", stopped.partial);
    assert!(!stopped.partial.iter().any(|p| p.contains("Ningún cambio")), "{:?}", stopped.partial);
    assert_eq!(ask("rh_t", &id1, false).status, "needsFullRowLogging", "full row logging is off again after a stopped read: {:?}", stopped.left_on);

    // Two reads of one table at once (two windows, #205): the second does not take the first's ledger entry for a
    // left-over one, neither turns full row logging off under the other, and it is off once both have ended.
    {
        let ledger = std::env::temp_dir().join(format!("celer-rh-overlap-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&ledger);
        let (other, mine) = std::thread::scope(|sc| {
            let other = sc.spawn(|| {
                let c2 = crate::jdbc::JdbcConn::connect(&cfg, rt3.clone(), crate::jdbc::informix_params).expect("segunda conexión para el historial");
                let fresh2 = || crate::jdbc::JdbcConn::connect(&cfg, rt3.clone(), crate::jdbc::informix_params);
                let env2 = rowhistory::Env { ledger: Some(&ledger), fresh: &fresh2, endpoint: &endpoint };
                rowhistory::run(&c2, &request(&db, "rh_t", Some(&id3), true), false, &cfg.user, &stop, &env2)
            });
            // Once the other read has noted the table (just before it turns full row logging on), this one starts.
            for _ in 0..300 {
                if ledger.exists() || other.is_finished() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let mine_env = rowhistory::Env { ledger: Some(&ledger), fresh: &fresh, endpoint: &endpoint };
            let mine = rowhistory::run(&open(), &request(&db, "rh_t", Some(&id1), true), false, &cfg.user, &stop, &mine_env);
            (other.join().expect("la otra lectura"), mine)
        });
        for h in [other.expect("historial de la otra lectura"), mine.expect("historial de esta lectura")] {
            println!("Lecturas a la vez: {} cambios, notas {:?}", h.events.len(), h.notes);
            assert_eq!(h.status, "ok", "{h:?}");
            assert!(!h.notes.iter().any(|n| n.contains("se interrumpió")) && h.left_on.is_none(), "{:?} {:?}", h.notes, h.left_on);
        }
        assert_eq!(ask("rh_t", &id1, false).status, "needsFullRowLogging", "off once both reads have ended");
        assert!(!ledger.exists(), "and the entry is forgotten");
    }

    // A database without log (creating it moves the connection there: the RAW table goes first).
    d.execute("DROP TABLE rh_raw", 10).unwrap();
    let _ = d.execute("CREATE DATABASE celer_nolog", 10);
    let nolog = run(&request("celer_nolog", "x", Some("1"), true), false).unwrap();
    assert!(nolog.status == "unavailable" && nolog.reason.contains("no tiene log"), "{nolog:?}");
}

/// «Historial de la fila» after fast recovery (#123): a table created, inserted into and updated after the last
/// checkpoint, then the server killed (`docker kill -s KILL`) before the next one. Fast recovery replays the CREATE TABLE
/// on start and stamps the partition's creation time with that moment (measured), so the row's real changes are older
/// than it and cannot be told from those of a dropped table that had the same partnum (tables created and dropped
/// first make that likely). The history shows none of them, says it is partial for that reason, never calls them a
/// dropped table's nor says the row had no changes, and shows a change made after the restart. It kills the server, so
/// it runs only against a container it may kill: CELER_INFORMIX_KILLABLE=1 with CELER_INFORMIX_CONTAINER (never the
/// shared WSL engines of a normal `engines.sh test`).
#[test]
fn informix_jdbc_row_history_after_fast_recovery() {
    use crate::rowhistory::{self, KeyPart, Request};
    let Some((mut cfg, rt)) = informix_jdbc_cfg() else { return };
    let (Ok(container), Ok("1")) = (std::env::var("CELER_INFORMIX_CONTAINER"), std::env::var("CELER_INFORMIX_KILLABLE").as_deref()) else {
        println!("Historial tras recuperación rápida: sin CELER_INFORMIX_KILLABLE=1 no se mata el servidor; no se comprueba");
        return;
    };
    let _guard = watchdog("historial tras recuperación rápida", 600);
    informix_wait_startup_tasks(&cfg, &rt);
    let mut d = jdbc_connect(rt.clone())(cfg.clone()).expect("conexión Informix por JDBC");
    let db = d.current_database().unwrap();
    if !try_rows(&mut *d, "SELECT 1 FROM sysmaster:sysdatabases WHERE name = 'syscdcv1'").is_ok_and(|r| !r.is_empty()) {
        println!("Historial tras recuperación rápida: el servidor no tiene syscdcv1; no se comprueba");
        return;
    }
    let full = format!("{db}:{}.rh_rec", cfg.user.trim());
    let _ = d.execute(&format!("EXECUTE FUNCTION syscdcv1:informix.cdc_set_fullrowlogging('{full}', 0)"), 10);
    d.execute("DROP TABLE IF EXISTS rh_rec", 10).unwrap();
    let partnum = |d: &mut dyn Driver| -> i64 {
        let rows = try_rows(d, "SELECT partnum FROM systables WHERE tabname = 'rh_rec'").unwrap();
        rows.first().and_then(|r| r.first()).map(txt).and_then(|v| v.trim().parse().ok()).expect("partnum de rh_rec")
    };
    // Dropped tables with the same name and key whose partnum the new table may take: their changes stay in the log.
    let mut dropped = Vec::new();
    for n in 0..3 {
        for sql in ["CREATE TABLE rh_rec (id INT PRIMARY KEY, v VARCHAR(20))".to_string(), format!("INSERT INTO rh_rec VALUES (1, 'borrada{n}')")] {
            d.execute(&sql, 10).unwrap_or_else(|e| panic!("{sql}\n→ {e}"));
        }
        dropped.push(partnum(&mut *d));
        d.execute("DROP TABLE rh_rec", 10).unwrap();
    }
    let docker = |args: &[&str]| Command::new("docker").args(args).status().is_ok_and(|s| s.success());
    // A checkpoint, then the table: its creation is after the last checkpoint when the server dies.
    assert!(docker(&["exec", &container, "bash", "-lc", "onmode -c"]), "onmode -c en {container}");
    let created = |d: &mut dyn Driver| -> i64 {
        let rows = try_rows(d, "SELECT p.created FROM sysmaster:sysptnhdr p, systables t WHERE t.tabname = 'rh_rec' AND p.partnum = t.partnum").unwrap();
        rows.first().and_then(|r| r.first()).map(txt).and_then(|v| v.trim().parse().ok()).expect("sysptnhdr.created de rh_rec")
    };
    for sql in ["CREATE TABLE rh_rec (id INT PRIMARY KEY, v VARCHAR(20))", "INSERT INTO rh_rec VALUES (1, 'antes')", "UPDATE rh_rec SET v = 'despues' WHERE id = 1"] {
        d.execute(sql, 10).unwrap_or_else(|e| panic!("{sql}\n→ {e}"));
    }
    let before = created(&mut *d);
    let ours = partnum(&mut *d);
    println!("rh_rec: partnum {ours}; las tablas borradas antes tenían {dropped:?}");
    drop(d);
    // The container's address (the JDBC test connects to it directly) may change when it starts again.
    let ip = || {
        let out = Command::new("docker").args(["inspect", "-f", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", &container]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let by_ip = cfg.host == ip();
    std::thread::sleep(Duration::from_secs(2));
    assert!(docker(&["kill", "-s", "KILL", &container]), "docker kill {container}");
    assert!(docker(&["start", &container]), "docker start {container}");
    informix_wait_up(&container);
    if by_ip {
        cfg.host = ip();
    }
    informix_wait_startup_tasks(&cfg, &rt);
    let mut d = jdbc_connect(rt.clone())(cfg.clone()).expect("conexión Informix por JDBC tras arrancar");
    let after = created(&mut *d);
    println!("rh_rec: sysptnhdr.created {before} antes de matar el servidor, {after} después de la recuperación rápida");
    assert!(after > before, "la recuperación rápida no reescribió la hora de creación ({before} → {after}): el caso no se reproduce");
    assert_eq!(try_rows(&mut *d, "SELECT v FROM rh_rec WHERE id = 1").unwrap().first().and_then(|r| r.first()).map(txt).as_deref().map(str::trim), Some("despues"));

    let (fresh_cfg, fresh_rt) = (cfg.clone(), rt.clone());
    let fresh = move || crate::jdbc::JdbcConn::connect(&fresh_cfg, fresh_rt.clone(), crate::jdbc::informix_params);
    let endpoint = format!("{}:{}", cfg.host, cfg.port.unwrap_or(9088)).to_lowercase();
    let env = rowhistory::Env { ledger: None, fresh: &fresh, endpoint: &endpoint };
    let req = Request { database: db, owner: String::new(), table: "rh_rec".into(), key: vec![KeyPart { column: "id".into(), value: "1".into() }], enable_full_row_logging: true };
    let stop = std::sync::atomic::AtomicBool::new(false);
    let mut admin_cfg = cfg.clone();
    admin_cfg.database = "sysadmin".into();
    let mut admin = crate::jdbc::connect(admin_cfg, rt.clone()).expect("conexión a sysadmin por JDBC");
    // The reader may not have the newest part of the log ready yet: a DBA's log switch, and the read asked again.
    let mut read = |what: &str| {
        let mut h = rowhistory::run(&fresh().unwrap(), &req, false, &cfg.user, &stop, &env).unwrap();
        for _ in 0..3 {
            if !h.partial.iter().any(|p| p.contains("se detuvo en la posición") || p.contains("todavía no están disponibles")) {
                break;
            }
            informix_switch_log(&mut admin);
            h = rowhistory::run(&fresh().unwrap(), &req, false, &cfg.user, &stop, &env).unwrap();
        }
        println!(
            "Historial tras recuperación rápida ({what}): {:?}\n  parcial {:?}\n  notas {:?}",
            h.events.iter().map(|e| (e.op, e.time, &e.after)).collect::<Vec<_>>(),
            h.partial,
            h.notes
        );
        h
    };
    let recovered = read("tras arrancar");
    // One more change, after the recovery: it is the table's, and shown.
    let changed = d.execute("UPDATE rh_rec SET v = 'tras' WHERE id = 1", 10);
    let later = changed.is_ok().then(|| read("tras un cambio posterior"));
    let _ = d.execute(&format!("EXECUTE FUNCTION syscdcv1:informix.cdc_set_fullrowlogging('{full}', 0)"), 10);
    let _ = d.execute("DROP TABLE rh_rec", 10);
    changed.expect("UPDATE tras arrancar");
    let later = later.unwrap();
    let some = |v: &[&str]| Some(v.iter().map(|x| Some(x.to_string())).collect::<Vec<_>>());
    for h in [&recovered, &later] {
        assert_eq!(h.status, "ok", "{h:?}");
        assert!(!h.stalled, "{:?}", h.partial);
        assert_eq!(h.shown_from, Some(after), "{h:?}");
        // Nothing from before the recovery: neither the row's own insert and update nor any dropped table's.
        assert!(h.events.iter().all(|e| e.time >= after), "{h:?}");
        assert!(h.events.iter().all(|e| e.after.as_ref().and_then(|a| a.get(1).cloned().flatten()).is_none_or(|v| !v.starts_with("borrada") && v != "antes" && v != "despues")), "{h:?}");
        assert!(!h.events.iter().any(|e| e.op == "insert"), "{h:?}");
        // The true reason it is partial, and not a false one.
        assert!(h.partial.iter().any(|p| p.contains("al recuperarse de una parada brusca") && p.contains("no se muestran")), "{:?}", h.partial);
        assert!(h.partial.iter().all(|p| p.contains("parada brusca") || p.contains("El servidor no lee el log en") || p.contains("no entrega el log")), "{:?}", h.partial);
        assert!(!h.notes.iter().chain(&h.partial).any(|n| n.contains("Se descartaron") || n.contains("tabla borrada") || n.contains("Ningún cambio") || n.contains("ya existía")), "{h:?}");
        // The range line's reason (#217): logs on disk skipped because of the rewritten creation time are said so.
        let range = h.range.as_ref().expect("the log range");
        println!("Historial tras recuperación rápida: rango {range:?}");
        assert_ne!(range.start_reason, rowhistory::StartReason::CreatedAfter, "{range:?}");
        if range.start_reason == rowhistory::StartReason::CreationReplayed {
            assert!(range.oldest_log < range.first_log && h.notes.iter().any(|n| n.contains("recuperación rápida")), "{range:?} {:?}", h.notes);
        }
    }
    assert!(recovered.events.is_empty(), "{recovered:?}");
    assert_eq!(later.events.iter().map(|e| e.op).collect::<Vec<_>>(), ["update"], "{later:?}");
    assert_eq!(later.events[0].after, some(&["1", "tras"]));
}

// ───────────────────────────────────────────────────────────────── test data generator (#172)
//
// A parent table and a child with a primary key, an identity, NOT NULL, unique, a foreign key, an enum or CHECK list, a
// CHECK range, a date, a date-time, a decimal, a boolean, text and bytes, on every engine. The dialog's catalog
// queries run first (dev/engine-sql.ts, stage "catalog"), then the values already in unique columns ("existing"), then
// 10,000 generated rows go in as the import writes them, in one transaction; their count, their foreign keys, their
// uniqueness, their lists and ranges and one row read back by its values are checked by SQL. Then a second run is
// rolled back (Cancelar), and a third commits while another session holds a manual transaction open (a console's):
// that one is left as it was.

/// Every row of `sql`'s first result, or the error (catalog queries an old server refuses are not a failure).
fn try_rows(d: &mut dyn Driver, sql: &str) -> anyhow::Result<Vec<Vec<Cell>>> {
    let out = d.execute(sql, 5000)?;
    let Some(first) = out.results.into_iter().find(|r| !r.columns.is_empty()) else { return Ok(vec![]) };
    let mut rows = first.rows;
    let mut more = first.has_more;
    while more {
        let f = d.fetch(5000)?;
        rows.extend(f.rows);
        more = f.has_more;
    }
    Ok(rows)
}

/// Where a driver's schema_foreign_keys reads the table's schema, and the table itself.
struct TdTarget {
    parent: ObjectRef,
    child: ObjectRef,
    /// A table of its own for the other session's open transaction.
    other: String,
    fk_path: Vec<String>,
}

/// The generator's statements for the child table: the catalog stage, its answers, the existing values, the inserts.
fn testdata_run(d: &mut dyn Driver, kind: &str, t: &TdTarget, rows: usize, seed: u64) -> (Vec<Statement>, Vec<Statement>) {
    let columns = d.table_columns(&t.child).unwrap();
    let quoted: Vec<String> = columns.iter().map(|c| d.quote_ident(&c.name)).collect();
    let qualified = d.qualified_name(&t.child);
    let server_info = d.server_info().unwrap_or_default();
    let fks: Vec<serde_json::Value> = d
        .schema_foreign_keys(&t.fk_path)
        .unwrap_or_else(|e| panic!("{kind}: claves foráneas: {e}"))
        .into_iter()
        .filter(|k| k.table.name.eq_ignore_ascii_case(&t.child.name))
        .map(|k| {
            let mut target = k.target.clone();
            if target.database.is_empty() {
                target.database = k.table.database.clone();
            }
            json!({
                "name": k.name, "columns": k.columns, "target": target, "targetColumns": k.target_columns,
                "targetQualified": d.qualified_name(&target),
                "targetQuoted": k.target_columns.iter().map(|c| d.quote_ident(c)).collect::<Vec<_>>(),
            })
        })
        .collect();
    assert_eq!(fks.len(), 1, "{kind}: la clave foránea de la tabla hija");
    let table = json!({ "database": t.child.database, "schema": t.child.schema, "name": t.child.name, "qualified": qualified });
    let shape = json!({ "kind": kind.split_whitespace().next().unwrap_or(kind), "testData": { "stage": "catalog", "serverInfo": server_info, "table": table, "columns": columns, "quoted": quoted, "fks": fks, "rows": rows, "seed": seed } });
    testdata_stages(d, kind, shape)
}

/// The dialog's three steps for `shape` (stage "catalog"): the catalog queries and their answers, the values already
/// in unique columns, then the inserts and their checks.
fn testdata_stages(d: &mut dyn Driver, kind: &str, shape: serde_json::Value) -> (Vec<Statement>, Vec<Statement>) {
    let (_, inserts, checks) = testdata_plan_stages(d, kind, shape);
    (inserts, checks)
}

/// The same, with the plan (column=generator, … as dev/engine-sql.ts writes it) first.
fn testdata_plan_stages(d: &mut dyn Driver, kind: &str, mut shape: serde_json::Value) -> (String, Vec<Statement>, Vec<Statement>) {
    let answer = |d: &mut dyn Driver, asked: &[Statement]| -> Vec<serde_json::Value> {
        asked
            .iter()
            .map(|st| match try_rows(d, &st.sql) {
                Ok(rows) => serde_json::to_value(rows).unwrap(),
                Err(e) if st.name.starts_with("catalog") => {
                    println!("  ({kind}: sin «{}»: {e})", st.name);
                    serde_json::Value::Null
                }
                Err(e) => panic!("{kind}: {}\n{}\n→ {e}", st.name, st.sql),
            })
            .collect()
    };
    let asked = generated(shape.clone());
    let answers = answer(d, &asked);
    shape["testData"]["answers"] = json!(answers);
    shape["testData"]["stage"] = json!("existing");
    let existing_asked = generated(shape.clone());
    let existing = answer(d, &existing_asked);
    shape["testData"]["existing"] = json!(existing);
    shape["testData"]["stage"] = json!("insert");
    let statements = generated(shape);
    let plan = statements.iter().find(|st| st.name.starts_with("plan:")).map(|st| st.name.clone()).unwrap_or_default();
    println!("  {kind} {plan}");
    let (inserts, checks): (Vec<Statement>, Vec<Statement>) = statements.into_iter().filter(|st| !st.name.starts_with("plan:")).partition(|st| st.name == "testdata insert");
    (plan, inserts, checks)
}

/// A unique integer key of `int_type` whose largest value is 5 below `top` (#196): the proposed sequence starts after
/// it, so 300 rows run past the type and the dialog stops on it, while 5 fit and go in. With `top` None (SQLite keeps
/// any integer in 8 bytes) the 300 go in.
fn testdata_sequence_range(d: &mut dyn Driver, kind: &str, obj: &ObjectRef, int_type: &str, top: Option<i64>) {
    let qualified = d.qualified_name(obj);
    let start = top.unwrap_or(32767) - 5;
    let setup = [format!("CREATE TABLE {qualified} (id {int_type} NOT NULL PRIMARY KEY, nota VARCHAR(10))"), format!("INSERT INTO {qualified} (id, nota) VALUES ({start}, 'a')")];
    let drop = format!("DROP TABLE {qualified}");
    let plan = testdata_proposed(d, kind, obj, &setup, &[&drop], 300);
    if let Some(top) = top {
        assert!(plan.contains("‖ problemas:") && plan.contains(&format!("llega a {}", start + 300)) && plan.contains(&format!("máximo {top}")), "{kind}: {plan}");
        let plan = testdata_proposed(d, kind, obj, &setup, &[], 5);
        assert!(!plan.contains("‖ problemas:"), "{kind}: 5 filas caben: {plan}");
        assert_eq!(scalar(d, &format!("SELECT MAX(id) FROM {qualified}")).trim(), top.to_string(), "{kind}");
        d.execute(&drop, 10).ok();
    } else {
        assert!(!plan.contains("‖ problemas:"), "{kind}: {plan}");
    }
    println!("✓ {kind}: una secuencia que no cabe en {int_type} se detiene antes de insertar");
}

/// PostgreSQL domains (#199): a domain over varchar(4) and a NOT NULL domain with a CHECK (VALUE > 0 AND VALUE <= 50)
/// are generated from their base type, keep the domain's NOT NULL and its CHECK (the server rejected the whole insert).
fn testdata_pg_domains(d: &mut dyn Driver, kind: &str, obj: &ObjectRef) {
    let qualified = d.qualified_name(obj);
    let drop = [format!("DROP TABLE IF EXISTS {qualified}"), "DROP DOMAIN IF EXISTS celer_td_code".into(), "DROP DOMAIN IF EXISTS celer_td_pos".into()];
    let drop: Vec<&str> = drop.iter().map(String::as_str).collect();
    let setup = [
        "CREATE DOMAIN celer_td_code AS VARCHAR(4)".to_string(),
        "CREATE DOMAIN celer_td_pos AS INT NOT NULL CHECK (VALUE > 0 AND VALUE <= 50)".to_string(),
        format!("CREATE TABLE {qualified} (id INT PRIMARY KEY, codigo celer_td_code, nombre celer_td_code NOT NULL, puntos celer_td_pos)"),
    ];
    let plan = testdata_proposed(d, kind, obj, &setup, &drop, 300);
    assert!(plan.contains("puntos=integer [0..50]"), "{kind}: {plan}");
    println!("✓ {kind}: columnas de dominio: 300 filas con su tipo base, NOT NULL y CHECK");
}

/// CHECKs with negative bounds (#200), which PostgreSQL stores as '-10'::integer and MySQL 8 as -(10): the ranges are
/// read and the 300 rows keep them (the checks of dev/engine-sql.ts look at every value).
fn testdata_negative_checks(d: &mut dyn Driver, kind: &str, obj: &ObjectRef, drop: &str) {
    let qualified = d.qualified_name(obj);
    let setup = [format!("CREATE TABLE {qualified} (id INT NOT NULL PRIMARY KEY, x INT NOT NULL CHECK (x BETWEEN -10 AND 10), y DECIMAL(6,2) CHECK (y >= -5.5), z INT CHECK (z > -3 AND z < 4))")];
    let plan = testdata_proposed(d, kind, obj, &setup, &[drop], 300);
    assert!(plan.contains("x=integer [-10..10]") && plan.contains("z=integer [-3..4]") && plan.contains("[-5.5.."), "{kind}: {plan}");
    println!("✓ {kind}: CHECK con límites negativos");
}

/// A table made by `setup` with the generators the dialog proposes: `rows` rows go in in one transaction, the checks
/// hold, and the plan (column=generator, …) is returned for the caller's own assertions. `drop` runs before and after.
fn testdata_proposed(d: &mut dyn Driver, kind: &str, obj: &ObjectRef, setup: &[String], drop: &[&str], rows: usize) -> String {
    for sql in drop {
        d.execute(sql, 10).ok();
    }
    for sql in setup {
        d.execute(sql, 10).unwrap_or_else(|e| panic!("{kind}: {sql}\n→ {e}"));
    }
    let columns = d.table_columns(obj).unwrap();
    let quoted: Vec<String> = columns.iter().map(|c| d.quote_ident(&c.name)).collect();
    let qualified = d.qualified_name(obj);
    let table = json!({ "database": obj.database, "schema": obj.schema, "name": obj.name, "qualified": qualified });
    let shape = json!({ "kind": kind.split_whitespace().next().unwrap_or(kind), "testData": {
        "stage": "catalog", "serverInfo": d.server_info().unwrap_or_default(), "table": table, "columns": columns, "quoted": quoted,
        "fks": [], "rows": rows, "seed": 178 } });
    let (plan, inserts, checks) = testdata_plan_stages(d, kind, shape);
    // The dialog stops on an error (‖ problemas: …): nothing to insert.
    if !plan.contains("‖ problemas:") {
        testdata_insert(d, kind, &inserts, true);
        run_generated(d, &checks);
    }
    for sql in drop {
        d.execute(sql, 10).ok();
    }
    plan
}

/// A table whose every column is left to the server (#194): the dialog's rows of defaults go in (Informix takes neither
/// DEFAULT VALUES nor DEFAULT in VALUES: 0 in its SERIAL, or NULL in a nullable column without a default) and all
/// three are there.
fn testdata_defaults(d: &mut dyn Driver, kind: &str, obj: &ObjectRef, ddl: &str, drop: &str) {
    d.execute(drop, 10).ok();
    d.execute(ddl, 10).unwrap_or_else(|e| panic!("{kind}: {ddl}\n→ {e}"));
    let columns = d.table_columns(obj).unwrap();
    let quoted: Vec<String> = columns.iter().map(|c| d.quote_ident(&c.name)).collect();
    let qualified = d.qualified_name(obj);
    let table = json!({ "database": obj.database, "schema": obj.schema, "name": obj.name, "qualified": qualified });
    let shape = json!({ "kind": kind.split_whitespace().next().unwrap_or(kind), "testData": {
        "stage": "insert", "serverInfo": d.server_info().unwrap_or_default(), "table": table, "columns": columns, "quoted": quoted,
        "fks": [], "answers": [], "existing": [], "rows": 3, "seed": 194, "allSkip": true } });
    let (inserts, checks): (Vec<Statement>, Vec<Statement>) = generated(shape).into_iter().filter(|st| !st.name.starts_with("plan:")).partition(|st| st.name == "testdata insert");
    assert_eq!(inserts.len(), 3, "{kind}: una fila de valores por defecto por sentencia");
    testdata_insert(d, kind, &inserts, true);
    run_generated(d, &checks);
    println!("✓ {kind}: filas solo con valores por defecto: {}", inserts[0].sql);
    d.execute(drop, 10).ok();
}

/// A nullable unique column that already holds a NULL (#195): on SQL Server and Informix a second NULL breaks the key,
/// so the dialog reads that one and generates no other; with NULL at 50 % the 200 rows go in on every engine (and the
/// others, where NULLs never clash, still get NULLs).
fn testdata_unique_null(d: &mut dyn Driver, kind: &str, obj: &ObjectRef, drop: &str) {
    let qualified = d.qualified_name(obj);
    d.execute(drop, 10).ok();
    for sql in [
        format!("CREATE TABLE {qualified} (id INT NOT NULL PRIMARY KEY, email VARCHAR(120) UNIQUE)"),
        format!("INSERT INTO {qualified} (id, email) VALUES (1, NULL)"),
        format!("INSERT INTO {qualified} (id, email) VALUES (2, 'a@b.es')"),
    ] {
        d.execute(&sql, 10).unwrap_or_else(|e| panic!("{kind}: {sql}\n→ {e}"));
    }
    let columns = d.table_columns(obj).unwrap();
    let quoted: Vec<String> = columns.iter().map(|c| d.quote_ident(&c.name)).collect();
    let table = json!({ "database": obj.database, "schema": obj.schema, "name": obj.name, "qualified": qualified });
    let shape = json!({ "kind": kind.split_whitespace().next().unwrap_or(kind), "testData": {
        "stage": "catalog", "serverInfo": d.server_info().unwrap_or_default(), "table": table, "columns": columns, "quoted": quoted,
        "fks": [], "rows": 200, "seed": 195, "nullPct": 50 } });
    let (inserts, checks) = testdata_stages(d, kind, shape);
    testdata_insert(d, kind, &inserts, true);
    run_generated(d, &checks);
    let nulls: usize = scalar(d, &format!("SELECT COUNT(*) FROM {qualified} WHERE email IS NULL")).trim().parse().unwrap();
    if kind.starts_with("mssql") || kind.starts_with("informix") {
        assert_eq!(nulls, 1, "{kind}: la tabla conserva su único NULL y no se genera otro");
    } else {
        assert!(nulls > 1, "{kind}: aquí los NULL no chocan y se siguen generando ({nulls})");
    }
    println!("✓ {kind}: columna única con un NULL previo: 200 filas, {nulls} NULL en total");
    d.execute(drop, 10).ok();
}

/// Runs the inserts in one transaction, as the dialog does (rolled back instead of committed when `commit` is false).
fn testdata_insert(d: &mut dyn Driver, kind: &str, inserts: &[Statement], commit: bool) -> Duration {
    testdata_try_insert(d, inserts, commit).unwrap_or_else(|e| panic!("{kind}: {e}"))
}

/// The same, with the failure as an error (after rolling back, as the dialog does).
fn testdata_try_insert(d: &mut dyn Driver, inserts: &[Statement], commit: bool) -> Result<Duration, String> {
    let t0 = Instant::now();
    d.close_cursor().ok();
    d.set_autocommit(false).unwrap();
    for (i, st) in inserts.iter().enumerate() {
        // The server's counts must reach the statement's rows, as the dialog checks (insertShortfall): a driver that
        // turns a refused value into a warning inserts nothing and says so only there.
        let failure = match d.execute(&st.sql, 1) {
            Err(e) => Some(e.to_string()),
            Ok(out) => {
                let counts: Vec<i64> = out.results.iter().filter_map(|r| r.rows_affected).filter(|n| *n >= 0).collect();
                let got: i64 = counts.iter().sum();
                match st.rows {
                    Some(want) if !counts.is_empty() && got < want as i64 => Some(format!("el servidor insertó {got} de {want} filas: {}", out.messages.join(" · "))),
                    _ => None,
                }
            }
        };
        if let Some(e) = failure {
            d.rollback().ok();
            d.set_autocommit(true).ok();
            return Err(format!("INSERT {} de {} falló: {e}\n{}", i + 1, inserts.len(), st.sql.chars().take(1500).collect::<String>()));
        }
    }
    if commit {
        d.commit().unwrap();
    } else {
        d.rollback().unwrap();
    }
    d.set_autocommit(true).unwrap();
    Ok(t0.elapsed())
}

fn testdata_suite(d: &mut dyn Driver, open_other: &dyn Fn() -> Box<dyn Driver>, kind: &str, ddl: &[&str], t: &TdTarget, cleanup: &[&str]) {
    println!("── datos de prueba: {kind} ({})", d.server_info().unwrap_or_default());
    for sql in cleanup.iter().chain(ddl) {
        if let Err(e) = d.execute(sql, 10) {
            assert!(cleanup.contains(sql), "{kind}: {sql}\n→ {e}");
        }
    }
    let parent = d.qualified_name(&t.parent);
    for id in 1..=50 {
        d.execute(&format!("INSERT INTO {parent} (id, nombre) VALUES ({id}, 'Padre {id}')"), 10).unwrap();
    }
    let child = d.qualified_name(&t.child);
    let count = |d: &mut dyn Driver, table: &str| -> usize { scalar(d, &format!("SELECT COUNT(*) FROM {table}")).trim().parse().unwrap() };

    // 10,000 rows, then every check.
    let (inserts, checks) = testdata_run(d, kind, t, 10_000, 172);
    let took = testdata_insert(d, kind, &inserts, true);
    println!("✓ {kind}: 10.000 filas en {} sentencias, {:.1} s ({:.0} filas/s)", inserts.len(), took.as_secs_f64(), 10_000.0 / took.as_secs_f64().max(0.001));
    run_generated(d, &checks);

    // Cancelar: 500 more rows in a transaction that is rolled back; none stays.
    let (inserts, _) = testdata_run(d, kind, t, 500, 173);
    testdata_insert(d, kind, &inserts, false);
    assert_eq!(count(d, &child), 10_000, "{kind}: Cancelar no deja ninguna fila");
    println!("✓ {kind}: cancelado, todo deshecho");

    // A console's manual transaction, open in its own session meanwhile, is not touched by the generator's commit.
    let mut other = open_other();
    other.set_autocommit(false).unwrap();
    other.execute(&format!("INSERT INTO {} (id) VALUES (1)", t.other), 10).unwrap();
    let (inserts, _) = testdata_run(d, kind, t, 200, 174);
    if kind == "sqlite" {
        // One writer per SQLite file: the console's pending write makes the generator give up (database is locked)
        // and undo its own work; the console's transaction stays open with its row, for it to end.
        let failed = testdata_try_insert(d, &inserts, true).expect_err("sqlite: el fichero está bloqueado por la consola");
        assert!(failed.contains("locked"), "{failed}");
        assert_eq!(count(d, &child), 10_000, "{kind}: nada a medias");
        assert_eq!(count(other.as_mut(), &t.other), 1, "{kind}: la consola conserva su fila pendiente");
    } else {
        testdata_insert(d, kind, &inserts, true);
        assert_eq!(count(d, &child), 10_200, "{kind}: los datos de prueba se guardan");
    }
    other.rollback().unwrap();
    other.set_autocommit(true).unwrap();
    assert_eq!(count(other.as_mut(), &t.other), 0, "{kind}: la transacción de la consola sigue siendo suya");
    println!("✓ {kind}: la transacción abierta de otra sesión no se mezcla");
    drop(other);
    for sql in cleanup {
        d.execute(sql, 10).ok();
    }
}

fn td_obj(database: &str, schema: &str, name: &str) -> ObjectRef {
    ObjectRef { database: database.into(), schema: schema.into(), name: name.into(), kind: "table".into() }
}

fn td_target(database: &str, schema: &str, fk_path: &[&str]) -> TdTarget {
    TdTarget { parent: td_obj(database, schema, "celer_td_parent"), child: td_obj(database, schema, "celer_td_child"), other: "celer_td_other".into(), fk_path: fk_path.iter().map(|s| s.to_string()).collect() }
}

const TD_PG_DDL: &[&str] = &[
    "CREATE TYPE celer_td_estado AS ENUM ('nuevo', 'enviado', 'entregado')",
    "CREATE TABLE celer_td_parent (id INT PRIMARY KEY, nombre VARCHAR(60) NOT NULL)",
    "CREATE TABLE celer_td_other (id INT)",
    "CREATE TABLE celer_td_child (
        id INT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY,
        codigo VARCHAR(12) NOT NULL UNIQUE,
        nombre VARCHAR(40) NOT NULL,
        apellidos VARCHAR(60),
        email VARCHAR(120) UNIQUE,
        parent_id INT NOT NULL REFERENCES celer_td_parent(id),
        estado celer_td_estado NOT NULL,
        prioridad VARCHAR(10) NOT NULL CHECK (prioridad IN ('baja', 'media', 'alta')),
        puntos INT CHECK (puntos BETWEEN 0 AND 100),
        alta DATE NOT NULL,
        momento TIMESTAMP,
        importe NUMERIC(10,2) NOT NULL CHECK (importe >= 0),
        activo BOOLEAN NOT NULL,
        notas TEXT,
        foto BYTEA,
        nif CHAR(9),
        telefono VARCHAR(20),
        ciudad VARCHAR(40),
        cp VARCHAR(5))",
];
const TD_PG_CLEANUP: &[&str] = &["DROP TABLE IF EXISTS celer_td_child", "DROP TABLE IF EXISTS celer_td_parent", "DROP TABLE IF EXISTS celer_td_other", "DROP TYPE IF EXISTS celer_td_estado"];

#[test]
fn testdata_postgres() {
    let Some(cfg) = pg_cfg() else { return };
    let mut d = crate::postgres::PostgresDriver::connect(cfg.clone()).expect("conexión PostgreSQL");
    let other = || Box::new(crate::postgres::PostgresDriver::connect(cfg.clone()).unwrap()) as Box<dyn Driver>;
    testdata_suite(&mut d, &other, "postgres", TD_PG_DDL, &td_target("celer", "public", &["celer", "public"]), TD_PG_CLEANUP);
    testdata_defaults(&mut d, "postgres", &td_obj("celer", "public", "celer_td_auto"), "CREATE TABLE celer_td_auto (id INT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, n INT DEFAULT 3)", "DROP TABLE IF EXISTS celer_td_auto");
    testdata_unique_null(&mut d, "postgres", &td_obj("celer", "public", "celer_td_unull"), "DROP TABLE IF EXISTS celer_td_unull");
    testdata_sequence_range(&mut d, "postgres", &td_obj("celer", "public", "celer_td_seq"), "SMALLINT", Some(32767));
    testdata_pg_domains(&mut d, "postgres", &td_obj("celer", "public", "celer_td_domain"));
    testdata_negative_checks(&mut d, "postgres", &td_obj("celer", "public", "celer_td_neg"), "DROP TABLE IF EXISTS celer_td_neg");
}

/// 100,000 rows into PostgreSQL well under a minute (the issue's bar), in the dialog's batches.
#[test]
fn testdata_postgres_100k() {
    let Some(cfg) = pg_cfg() else { return };
    let mut d = crate::postgres::PostgresDriver::connect(cfg).expect("conexión PostgreSQL");
    let d: &mut dyn Driver = &mut d;
    for sql in TD_PG_CLEANUP.iter().chain(TD_PG_DDL) {
        d.execute(sql, 10).unwrap();
    }
    for id in 1..=50 {
        d.execute(&format!("INSERT INTO celer_td_parent (id, nombre) VALUES ({id}, 'Padre {id}')"), 10).unwrap();
    }
    let t = td_target("celer", "public", &["celer", "public"]);
    let t0 = Instant::now();
    let (inserts, _) = testdata_run(d, "postgres", &t, 100_000, 1);
    let generated_in = t0.elapsed();
    let took = testdata_insert(d, "postgres", &inserts, true);
    let total = t0.elapsed();
    println!("✓ postgres: 100.000 filas generadas en {:.1} s e insertadas en {:.1} s ({:.0} filas/s)", generated_in.as_secs_f64(), took.as_secs_f64(), 100_000.0 / took.as_secs_f64());
    assert_eq!(scalar(d, "SELECT COUNT(*) FROM celer_td_child"), "100000");
    assert!(total < Duration::from_secs(45), "100.000 filas en {total:?}");
    for sql in TD_PG_CLEANUP {
        d.execute(sql, 10).unwrap();
    }
}

/// MySQL, and MariaDB in the second run of dev/wsl/engines.sh (it runs the tests named "mysql").
/// The MySQL / MariaDB tables of the test data suite (natively and through ODBC).
const TD_MY_DDL: &[&str] = &[
    "CREATE TABLE celer_td_parent (id INT PRIMARY KEY, nombre VARCHAR(60) NOT NULL) ENGINE=InnoDB",
    "CREATE TABLE celer_td_other (id INT) ENGINE=InnoDB",
    "CREATE TABLE celer_td_child (
        id INT AUTO_INCREMENT PRIMARY KEY,
        codigo VARCHAR(12) NOT NULL UNIQUE,
        nombre VARCHAR(40) NOT NULL,
        apellidos VARCHAR(60),
        email VARCHAR(120) UNIQUE,
        parent_id INT NOT NULL,
        estado ENUM('nuevo', 'enviado', 'entregado') NOT NULL,
        prioridad VARCHAR(10) NOT NULL CHECK (prioridad IN ('baja', 'media', 'alta')),
        puntos INT CHECK (puntos BETWEEN 0 AND 100),
        alta DATE NOT NULL,
        momento DATETIME,
        importe DECIMAL(10,2) NOT NULL CHECK (importe >= 0),
        activo BOOLEAN NOT NULL,
        notas TEXT,
        foto VARBINARY(32),
        nif CHAR(9),
        telefono VARCHAR(20),
        ciudad VARCHAR(40),
        cp VARCHAR(5),
        CONSTRAINT fk_celer_td_parent FOREIGN KEY (parent_id) REFERENCES celer_td_parent(id)) ENGINE=InnoDB",
];

#[test]
fn testdata_mysql() {
    let Some(cfg) = mysql_cfg() else { return };
    let db = cfg.database.clone();
    let mut d = crate::mysql::MysqlDriver::connect(cfg.clone()).expect("conexión MySQL / MariaDB");
    let other = || Box::new(crate::mysql::MysqlDriver::connect(cfg.clone()).unwrap()) as Box<dyn Driver>;
    let cleanup = ["DROP TABLE IF EXISTS celer_td_child", "DROP TABLE IF EXISTS celer_td_parent", "DROP TABLE IF EXISTS celer_td_other"];
    testdata_suite(&mut d, &other, "mysql", TD_MY_DDL, &td_target(&db, &db, &[&db, &db]), &cleanup);
    testdata_defaults(&mut d, "mysql", &td_obj(&db, &db, "celer_td_auto"), "CREATE TABLE celer_td_auto (id INT AUTO_INCREMENT PRIMARY KEY, n INT DEFAULT 3) ENGINE=InnoDB", "DROP TABLE IF EXISTS celer_td_auto");
    testdata_unique_null(&mut d, "mysql", &td_obj(&db, &db, "celer_td_unull"), "DROP TABLE IF EXISTS celer_td_unull");
    d.execute("DROP TABLE IF EXISTS celer_td_seq", 10).ok();
    testdata_sequence_range(&mut d, "mysql", &td_obj(&db, &db, "celer_td_seq"), "TINYINT UNSIGNED", Some(255));
    testdata_negative_checks(&mut d, "mysql", &td_obj(&db, &db, "celer_td_neg"), "DROP TABLE IF EXISTS celer_td_neg");
}

/// MySQL 8 marks a DEFAULT CURRENT_TIMESTAMP column DEFAULT_GENERATED in EXTRA (#178): it is a plain column, not
/// identity (a data comparison's sync script updates it, the test data generator gives it values); auto_increment and
/// VIRTUAL / STORED generated columns are still the server's. MariaDB runs it too (its EXTRA has no DEFAULT_GENERATED).
#[test]
fn mysql_default_generated_is_not_identity() {
    let Some(cfg) = mysql_cfg() else { return };
    let db = cfg.database.clone();
    let mut d = crate::mysql::MysqlDriver::connect(cfg).expect("conexión MySQL / MariaDB");
    let kind = format!("mysql ({})", d.server_info().unwrap_or_default());
    let obj = td_obj(&db, &db, "celer_td_defgen");
    let setup = ["CREATE TABLE celer_td_defgen (id INT AUTO_INCREMENT PRIMARY KEY, k INT NOT NULL, \
        created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, \
        updated_at TIMESTAMP NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP, \
        v INT AS (k + 1) VIRTUAL, s INT AS (k + 2) STORED, note VARCHAR(10)) ENGINE=InnoDB"
        .to_string()];
    d.execute("DROP TABLE IF EXISTS celer_td_defgen", 10).ok();
    d.execute(&setup[0], 10).unwrap();
    let cols = d.table_columns(&obj).unwrap();
    let identity = |name: &str| cols.iter().find(|c| c.name == name).unwrap().identity;
    assert!(identity("id") && identity("v") && identity("s"), "{kind}: auto_increment y columnas generadas");
    assert!(!identity("created_at") && !identity("updated_at"), "{kind}: DEFAULT CURRENT_TIMESTAMP no es identidad");
    let plan = testdata_proposed(&mut d, &kind, &obj, &setup, &["DROP TABLE IF EXISTS celer_td_defgen"], 50);
    assert!(!plan.contains("created_at=skip") && plan.contains("v=skip") && plan.contains("s=skip"), "{kind}: {plan}");
    println!("✓ {kind}: DEFAULT CURRENT_TIMESTAMP recibe valores; las generadas, no");
}

/// Column types whose values the server checks beyond the type name, with the generators the dialog proposes: JSON
/// (#179: on MariaDB a LONGTEXT with an implicit json_valid CHECK, which plain text broke), BIT(n) as integers of n
/// bits and spatial columns left NULL (#198: text was rejected by both).
#[test]
fn testdata_mysql_types() {
    let Some(cfg) = mysql_cfg() else { return };
    let db = cfg.database.clone();
    let mut d = crate::mysql::MysqlDriver::connect(cfg).expect("conexión MySQL / MariaDB");
    let kind = format!("mysql ({})", d.server_info().unwrap_or_default());
    let obj = td_obj(&db, &db, "celer_td_types");
    let setup = ["CREATE TABLE celer_td_types (id INT NOT NULL PRIMARY KEY, datos JSON NOT NULL, extra JSON, \
        flags BIT(8) NOT NULL, tres BIT(3), zona GEOMETRY, sitio POINT) ENGINE=InnoDB"
        .to_string()];
    let drop = ["DROP TABLE IF EXISTS celer_td_types"];
    d.execute(drop[0], 10).ok();
    let plan = testdata_proposed(&mut d, &kind, &obj, &setup, &[], 200);
    assert!(plan.contains("datos=json") && plan.contains("extra=json"), "{kind}: {plan}");
    assert!(plan.contains("flags=integer") && plan.contains("tres=integer") && plan.contains("zona=null") && plan.contains("sitio=null"), "{kind}: {plan}");
    assert_eq!(scalar(&mut d, "SELECT COUNT(*) FROM celer_td_types WHERE flags > 255 OR tres > 7").trim(), "0", "{kind}");
    assert_ne!(scalar(&mut d, "SELECT COUNT(DISTINCT flags) FROM celer_td_types").trim(), "1", "{kind}: BIT(8) toma valores variados");
    d.execute(drop[0], 10).unwrap();
    println!("✓ {kind}: tipos con comprobación del servidor: 200 filas");
}

/// A table whose storage engine takes no transactions (#197: MyISAM; Aria on MariaDB): the dialog reads it and warns
/// that rows written before a failure or a Cancelar stay; an InnoDB table does not. A failing insert in the dialog's
/// transaction leaves the rows before it, which is what the warning says.
#[test]
fn testdata_mysql_non_transactional() {
    let Some(cfg) = mysql_cfg() else { return };
    let db = cfg.database.clone();
    let mut d = crate::mysql::MysqlDriver::connect(cfg).expect("conexión MySQL / MariaDB");
    let info = d.server_info().unwrap_or_default();
    let kind = format!("mysql ({info})");
    let obj = td_obj(&db, &db, "celer_td_myisam");
    let drop = ["DROP TABLE IF EXISTS celer_td_myisam"];
    let mut engines = vec!["MyISAM"];
    if info.contains("MariaDB") {
        engines.push("Aria");
    }
    for engine in engines {
        let setup = [format!("CREATE TABLE celer_td_myisam (id INT NOT NULL PRIMARY KEY, nota VARCHAR(10)) ENGINE={engine}")];
        let plan = testdata_proposed(&mut d, &kind, &obj, &setup, &drop, 20);
        assert!(plan.contains(&format!("‖ sin transacciones: {engine}")), "{kind}: {plan}");
        // What the warning says: a failure inside the transaction leaves the rows before it.
        d.execute(&setup[0], 10).unwrap();
        let rows: Vec<Statement> = ["INSERT INTO celer_td_myisam VALUES (1, 'a')", "INSERT INTO celer_td_myisam VALUES (1, 'b')"].iter().map(|sql| Statement { name: "testdata insert".into(), sql: sql.to_string(), rows: None }).collect();
        assert!(testdata_try_insert(&mut d, &rows, true).is_err());
        assert_eq!(scalar(&mut d, "SELECT COUNT(*) FROM celer_td_myisam").trim(), "1", "{kind}: {engine} conserva la fila anterior al fallo");
        d.execute(drop[0], 10).unwrap();
    }
    let setup = ["CREATE TABLE celer_td_myisam (id INT NOT NULL PRIMARY KEY, nota VARCHAR(10)) ENGINE=InnoDB".to_string()];
    let plan = testdata_proposed(&mut d, &kind, &obj, &setup, &drop, 20);
    assert!(!plan.contains("sin transacciones"), "{kind}: {plan}");
    println!("✓ {kind}: las tablas sin transacciones se avisan");
}

#[test]
fn testdata_mssql() {
    let Some(mut master) = mssql("master") else { return };
    master.execute("IF DB_ID('celer_test') IS NULL CREATE DATABASE celer_test", 10).unwrap();
    drop(master);
    let mut d = mssql("celer_test").unwrap();
    let other = || Box::new(mssql("celer_test").unwrap()) as Box<dyn Driver>;
    let ddl = [
        "CREATE TABLE dbo.celer_td_parent (id INT PRIMARY KEY, nombre NVARCHAR(60) NOT NULL)",
        "CREATE TABLE dbo.celer_td_other (id INT)",
        "CREATE TABLE dbo.celer_td_child (
            id INT IDENTITY PRIMARY KEY,
            codigo NVARCHAR(12) NOT NULL UNIQUE,
            nombre NVARCHAR(40) NOT NULL,
            apellidos NVARCHAR(60),
            email NVARCHAR(120) UNIQUE,
            parent_id INT NOT NULL REFERENCES dbo.celer_td_parent(id),
            estado NVARCHAR(10) NOT NULL CHECK (estado IN ('nuevo', 'enviado', 'entregado')),
            prioridad VARCHAR(10) NOT NULL CHECK (prioridad IN ('baja', 'media', 'alta')),
            puntos INT CHECK (puntos BETWEEN 0 AND 100),
            alta DATE NOT NULL,
            momento DATETIME,
            importe DECIMAL(10,2) NOT NULL CHECK (importe >= 0),
            activo BIT NOT NULL,
            notas NVARCHAR(MAX),
            foto VARBINARY(32),
            nif CHAR(9),
            telefono VARCHAR(20),
            ciudad NVARCHAR(40),
            cp VARCHAR(5),
            rv ROWVERSION)",
    ];
    let cleanup = [
        "IF OBJECT_ID('dbo.celer_td_child') IS NOT NULL DROP TABLE dbo.celer_td_child",
        "IF OBJECT_ID('dbo.celer_td_parent') IS NOT NULL DROP TABLE dbo.celer_td_parent",
        "IF OBJECT_ID('dbo.celer_td_other') IS NOT NULL DROP TABLE dbo.celer_td_other",
    ];
    testdata_suite(&mut d, &other, "mssql", &ddl, &td_target("celer_test", "dbo", &["celer_test", "dbo"]), &cleanup);
    testdata_defaults(&mut d, "mssql", &td_obj("celer_test", "dbo", "celer_td_auto"), "CREATE TABLE dbo.celer_td_auto (id INT IDENTITY PRIMARY KEY, n INT DEFAULT 3)", "IF OBJECT_ID('dbo.celer_td_auto') IS NOT NULL DROP TABLE dbo.celer_td_auto");
    testdata_unique_null(&mut d, "mssql", &td_obj("celer_test", "dbo", "celer_td_unull"), "IF OBJECT_ID('dbo.celer_td_unull') IS NOT NULL DROP TABLE dbo.celer_td_unull");
    d.execute("IF OBJECT_ID('dbo.celer_td_seq') IS NOT NULL DROP TABLE dbo.celer_td_seq", 10).ok();
    testdata_sequence_range(&mut d, "mssql", &td_obj("celer_test", "dbo", "celer_td_seq"), "SMALLINT", Some(32767));
    testdata_negative_checks(&mut d, "mssql", &td_obj("celer_test", "dbo", "celer_td_neg"), "IF OBJECT_ID('dbo.celer_td_neg') IS NOT NULL DROP TABLE dbo.celer_td_neg");
    // JSON in NVARCHAR(MAX) behind ISJSON(…) = 1 / > 0 (#179): the JSON generator, which the CHECK takes.
    // N'…' literals in a CHECK (#183): the list generator, whose values the CHECK takes.
    let setup = ["CREATE TABLE dbo.celer_td_types (id INT NOT NULL PRIMARY KEY, datos NVARCHAR(MAX) NOT NULL CHECK (ISJSON(datos) = 1), extra NVARCHAR(MAX) CHECK (ISJSON(extra) > 0), b NVARCHAR(5) NOT NULL CHECK (b IN (N'x', N'y')))".to_string()];
    let plan = testdata_proposed(&mut d, "mssql", &td_obj("celer_test", "dbo", "celer_td_types"), &setup, &["IF OBJECT_ID('dbo.celer_td_types') IS NOT NULL DROP TABLE dbo.celer_td_types"], 200);
    assert!(plan.contains("datos=json") && plan.contains("extra=json") && plan.contains("b=list"), "mssql: {plan}");
}

#[test]
fn testdata_sqlite() {
    let dir = std::env::temp_dir().join(format!("celer-testdata-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("td.db");
    let _ = std::fs::remove_file(&file);
    let open = || {
        let mut cfg = ConnConfig::default();
        cfg.kind = DbKind::Sqlite;
        cfg.id = "testdata-sqlite".into();
        cfg.file_path = file.to_string_lossy().into_owned();
        crate::sqlite::SqliteDriver::connect(cfg).expect("SQLite")
    };
    let mut d = open();
    let other = || Box::new(open()) as Box<dyn Driver>;
    let ddl = [
        "PRAGMA foreign_keys = ON",
        "CREATE TABLE celer_td_parent (id INTEGER PRIMARY KEY, nombre TEXT NOT NULL)",
        "CREATE TABLE celer_td_other (id INT)",
        "CREATE TABLE celer_td_child (
            id INTEGER PRIMARY KEY,
            codigo VARCHAR(12) NOT NULL UNIQUE,
            nombre VARCHAR(40) NOT NULL,
            apellidos VARCHAR(60),
            email VARCHAR(120) UNIQUE,
            parent_id INTEGER NOT NULL REFERENCES celer_td_parent(id),
            estado TEXT NOT NULL CHECK (estado IN ('nuevo', 'enviado', 'entregado')),
            prioridad VARCHAR(10) NOT NULL CHECK (prioridad IN ('baja', 'media', 'alta')),
            puntos INTEGER CHECK (puntos BETWEEN 0 AND 100),
            alta DATE NOT NULL,
            momento DATETIME,
            importe NUMERIC(10,2) NOT NULL CHECK (importe >= 0),
            activo BOOLEAN NOT NULL,
            notas TEXT,
            foto BLOB,
            nif CHAR(9),
            telefono VARCHAR(20),
            ciudad VARCHAR(40),
            cp VARCHAR(5))",
    ];
    let cleanup = ["DROP TABLE IF EXISTS celer_td_child", "DROP TABLE IF EXISTS celer_td_parent", "DROP TABLE IF EXISTS celer_td_other"];
    testdata_suite(&mut d, &other, "sqlite", &ddl, &td_target("main", "main", &["main", "main"]), &cleanup);
    testdata_defaults(&mut d, "sqlite", &td_obj("main", "main", "celer_td_auto"), "CREATE TABLE celer_td_auto (id INTEGER PRIMARY KEY, n INT DEFAULT 3)", "DROP TABLE IF EXISTS celer_td_auto");
    testdata_unique_null(&mut d, "sqlite", &td_obj("main", "main", "celer_td_unull"), "DROP TABLE IF EXISTS celer_td_unull");
    testdata_sequence_range(&mut d, "sqlite", &td_obj("main", "main", "celer_td_seq"), "SMALLINT", None);
    testdata_negative_checks(&mut d, "sqlite", &td_obj("main", "main", "celer_td_neg"), "DROP TABLE IF EXISTS celer_td_neg");
    // `INTEGER PRIMARY KEY DESC` is not the rowid alias (#201): the generator gives it values, which its NOT NULL needs.
    let setup = ["CREATE TABLE celer_td_desc (x INTEGER PRIMARY KEY DESC NOT NULL, y TEXT)".to_string()];
    let plan = testdata_proposed(&mut d, "sqlite", &td_obj("main", "main", "celer_td_desc"), &setup, &["DROP TABLE IF EXISTS celer_td_desc"], 300);
    assert!(plan.contains("x=sequence"), "sqlite: {plan}");
    // SQLite has the foreign keys checked only with the pragma: the generated rows hold anyway.
    let _ = std::fs::remove_dir_all(&dir);
}

/// SQLite keys that are not the rowid alias (`INT NOT NULL PRIMARY KEY`, a composite key): the generator gives them
/// values (they were taken for auto-filled, left out, and the insert failed on NOT NULL).
#[test]
fn testdata_sqlite_int_keys() {
    let mut cfg = ConnConfig::default();
    cfg.kind = DbKind::Sqlite;
    cfg.id = "testdata-sqlite-keys".into();
    cfg.file_path = ":memory:".into();
    let mut d = crate::sqlite::SqliteDriver::connect(cfg).expect("SQLite");
    d.execute("CREATE TABLE celer_td_parent (id INTEGER PRIMARY KEY, nombre TEXT NOT NULL)", 10).unwrap();
    d.execute("INSERT INTO celer_td_parent (id, nombre) VALUES (1, 'a'), (2, 'b'), (3, 'c'), (4, 'd'), (5, 'e')", 10).unwrap();
    let children = [
        ("celer_td_int", "CREATE TABLE celer_td_int (id INT NOT NULL PRIMARY KEY, parent_id INT NOT NULL REFERENCES celer_td_parent(id), codigo VARCHAR(12) NOT NULL)"),
        ("celer_td_lines", "CREATE TABLE celer_td_lines (pedido_id INT NOT NULL REFERENCES celer_td_parent(id), linea INT NOT NULL, codigo VARCHAR(12) NOT NULL, PRIMARY KEY (pedido_id, linea))"),
    ];
    for (name, ddl) in children {
        d.execute(ddl, 10).unwrap();
        let mut t = td_target("main", "main", &["main", "main"]);
        t.child = td_obj("main", "main", name);
        assert!(d.table_columns(&t.child).unwrap().iter().all(|c| !c.identity), "{name}: no column is filled by SQLite");
        let (inserts, checks) = testdata_run(&mut d, "sqlite", &t, 300, 172);
        testdata_insert(&mut d, "sqlite", &inserts, true);
        for st in &checks {
            let got = try_rows(&mut d, &st.sql).unwrap_or_else(|e| panic!("{name}: {}\n{}\n→ {e}", st.name, st.sql));
            assert_eq!(Some(got.len()), st.rows, "{name}: {}", st.name);
        }
    }
}

const TD_IFX_DDL: &[&str] = &[
    "CREATE TABLE celer_td_parent (id INT NOT NULL PRIMARY KEY, nombre VARCHAR(60) NOT NULL)",
    "CREATE TABLE celer_td_other (id INT)",
    "CREATE TABLE celer_td_child (
        id SERIAL NOT NULL PRIMARY KEY,
        codigo VARCHAR(12) NOT NULL UNIQUE,
        nombre VARCHAR(40) NOT NULL,
        apellidos VARCHAR(60),
        email VARCHAR(120) UNIQUE,
        parent_id INT NOT NULL REFERENCES celer_td_parent(id),
        estado VARCHAR(10) NOT NULL CHECK (estado IN ('nuevo', 'enviado', 'entregado')),
        prioridad VARCHAR(10) NOT NULL CHECK (prioridad IN ('baja', 'media', 'alta')),
        puntos INT CHECK (puntos BETWEEN 0 AND 100),
        alta DATE NOT NULL,
        momento DATETIME YEAR TO SECOND,
        importe DECIMAL(10,2) NOT NULL CHECK (importe >= 0),
        activo BOOLEAN NOT NULL,
        notas LVARCHAR(500),
        foto BYTE,
        nif CHAR(9),
        telefono VARCHAR(20),
        ciudad VARCHAR(40),
        cp VARCHAR(5))",
];
const TD_IFX_CLEANUP: &[&str] = &["DROP TABLE IF EXISTS celer_td_child", "DROP TABLE IF EXISTS celer_td_parent", "DROP TABLE IF EXISTS celer_td_other"];

fn testdata_informix_via(via: &str, cfg: ConnConfig, connect: &Connect) {
    let mut d = connect(cfg.clone()).unwrap_or_else(|e| panic!("conexión Informix por {via}: {e}"));
    let other = || connect(cfg.clone()).unwrap_or_else(|e| panic!("otra sesión Informix por {via}: {e}"));
    let db = cfg.database.clone();
    let owner = cfg.user.clone();
    let kind = format!("informix ({via})");
    testdata_suite(d.as_mut(), &other, &kind, TD_IFX_DDL, &td_target(&db, &owner, &[&db]), TD_IFX_CLEANUP);
    // Informix has no DEFAULT VALUES: 0 in the SERIAL (BIGSERIAL too), or NULL in a nullable column without a default.
    let auto = td_obj(&db, &owner, "celer_td_auto");
    let drop = "DROP TABLE IF EXISTS celer_td_auto";
    testdata_defaults(d.as_mut(), &kind, &auto, "CREATE TABLE celer_td_auto (n INT DEFAULT 3, id SERIAL NOT NULL PRIMARY KEY)", drop);
    testdata_defaults(d.as_mut(), &kind, &auto, "CREATE TABLE celer_td_auto (id BIGSERIAL NOT NULL, n INT DEFAULT 3)", drop);
    testdata_defaults(d.as_mut(), &kind, &auto, "CREATE TABLE celer_td_auto (n INT DEFAULT 3, notas VARCHAR(20))", drop);
    testdata_unique_null(d.as_mut(), &kind, &td_obj(&db, &owner, "celer_td_unull"), "DROP TABLE IF EXISTS celer_td_unull");
    d.execute("DROP TABLE IF EXISTS celer_td_seq", 10).ok();
    testdata_sequence_range(d.as_mut(), &kind, &td_obj(&db, &owner, "celer_td_seq"), "SMALLINT", Some(32767));
    testdata_negative_checks(d.as_mut(), &kind, &td_obj(&db, &owner, "celer_td_neg"), "DROP TABLE IF EXISTS celer_td_neg");
    // Multi-field INTERVALs (#182): the constant is written in the column's qualifier ('1:00' for HOUR TO MINUTE…).
    let setup = ["CREATE TABLE celer_td_intv (id SERIAL NOT NULL PRIMARY KEY, a INTERVAL HOUR TO MINUTE, b INTERVAL DAY TO SECOND NOT NULL, \
        c INTERVAL YEAR TO MONTH, d INTERVAL DAY(3) TO DAY, e INTERVAL MINUTE TO FRACTION(3), f INTERVAL YEAR(5) TO YEAR, g INTERVAL HOUR TO SECOND)".to_string()];
    let plan = testdata_proposed(d.as_mut(), &kind, &td_obj(&db, &owner, "celer_td_intv"), &setup, &["DROP TABLE IF EXISTS celer_td_intv"], 50);
    assert!(!plan.contains("‖ problemas:"), "{kind}: {plan}");
    println!("✓ {kind}: columnas INTERVAL de varios campos: 50 filas");
}

#[test]
fn testdata_informix() {
    let Some((cfg, lib)) = informix_cfg() else { return };
    testdata_informix_via("DRDA", cfg, &drda_connect(lib));
}

#[test]
fn testdata_informix_jdbc() {
    let Some((cfg, rt)) = informix_jdbc_cfg() else { return };
    testdata_informix_via("JDBC", cfg, &jdbc_connect(rt));
}

/// Generic ODBC (CELER_ODBC_TEST: PostgreSQL through psqlODBC in dev/wsl/engines.sh): the dialect is the engine
/// the driver reports, the catalog is read as that engine's.
#[test]
fn testdata_odbc() {
    let Ok(conn_str) = std::env::var("CELER_ODBC_TEST") else { return };
    let open = || {
        let cfg = ConnConfig { kind: DbKind::Odbc, odbc_conn_str: conn_str.clone(), ..Default::default() };
        Box::new(crate::odbc_driver::OdbcDriver::connect(cfg, crate::odbc::system_manager().to_string()).expect("conexión ODBC")) as Box<dyn Driver>
    };
    let mut d = open();
    let db = d.current_database().unwrap_or_default();
    testdata_suite(d.as_mut(), &open, "odbc", TD_PG_DDL, &td_target(db.trim(), "public", &[]), TD_PG_CLEANUP);
    testdata_defaults(d.as_mut(), "odbc", &td_obj(db.trim(), "public", "celer_td_auto"), "CREATE TABLE celer_td_auto (id INT GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, n INT DEFAULT 3)", "DROP TABLE IF EXISTS celer_td_auto");
    testdata_unique_null(d.as_mut(), "odbc", &td_obj(db.trim(), "public", "celer_td_unull"), "DROP TABLE IF EXISTS celer_td_unull");
    d.execute("DROP TABLE IF EXISTS celer_td_seq", 10).ok();
    testdata_sequence_range(d.as_mut(), "odbc", &td_obj(db.trim(), "public", "celer_td_seq"), "SMALLINT", Some(32767));
    testdata_pg_domains(d.as_mut(), "odbc", &td_obj(db.trim(), "public", "celer_td_domain"));
    testdata_negative_checks(d.as_mut(), "odbc", &td_obj(db.trim(), "public", "celer_td_neg"), "DROP TABLE IF EXISTS celer_td_neg");
}

/// Generic ODBC to MariaDB (CELER_ODBC_MYSQL_TEST: MariaDB Connector/ODBC in dev/wsl/engines.sh), #181: the driver
/// names an ENUM column only "enum", so its values come from information_schema; a value outside them would be turned
/// by the driver into a warning with 0 rows inserted, and the suite's checks would find the rows missing.
#[test]
fn testdata_odbc_mysql() {
    let Ok(conn_str) = std::env::var("CELER_ODBC_MYSQL_TEST") else { return };
    let open = || {
        let cfg = ConnConfig { kind: DbKind::Odbc, odbc_conn_str: conn_str.clone(), ..Default::default() };
        Box::new(crate::odbc_driver::OdbcDriver::connect(cfg, crate::odbc::system_manager().to_string()).expect("conexión ODBC")) as Box<dyn Driver>
    };
    let mut d = open();
    let db = d.current_database().unwrap_or_default();
    let db = db.trim();
    let cleanup = ["DROP TABLE IF EXISTS celer_td_child", "DROP TABLE IF EXISTS celer_td_parent", "DROP TABLE IF EXISTS celer_td_other"];
    testdata_suite(d.as_mut(), &open, "odbc", TD_MY_DDL, &td_target(db, "", &[]), &cleanup);
}


// ───────────────────────────────────────────────────────────────── MongoDB
//   CELER_MONGO_TEST="mongodb://celer:celer@localhost:27027/celer?authSource=admin" (dev/wsl/engines.sh), seeded by
//   dev/seed-mongo.js: customers (3), events (200,000, nested fields and arrays), the view vip_customers, validated.

fn mongo_cfg() -> Option<ConnConfig> {
    let uri = std::env::var("CELER_MONGO_TEST").ok()?;
    Some(ConnConfig { kind: DbKind::Mongo, name: "mongo-test".into(), odbc_conn_str: uri, encryption: "disable".into(), ..Default::default() })
}

fn mongo(read_only: bool) -> Option<crate::mongo::MongoDriver> {
    let cfg = ConnConfig { read_only, ..mongo_cfg()? };
    Some(crate::mongo::MongoDriver::connect(cfg).expect("conectar a MongoDB"))
}

fn names(nodes: &[crate::model::MetaNode]) -> Vec<String> {
    nodes.iter().map(|n| n.name.clone()).collect()
}

/// Driver, statements, types, paging over 200k documents, metadata, DDL, completion, CRUD and edits by _id.
#[test]
fn mongo_engine() {
    let Some(mut d) = mongo(false) else { return };
    let _guard = watchdog("mongo_engine", 300);
    let info = d.server_info().unwrap();
    assert!(info.starts_with("MongoDB 8"), "{info}");
    assert_eq!(d.current_database().unwrap(), "celer");
    assert!(d.databases().unwrap().contains(&"celer".to_string()));

    // Explorer: databases → folders → collections / views → fields and indexes.
    assert!(names(&d.children(&[]).unwrap()).contains(&"celer".to_string()));
    let folders = d.children(&["celer".into()]).unwrap();
    assert_eq!(folders.iter().map(|n| n.path.last().unwrap().as_str()).collect::<Vec<_>>(), ["collections", "views"]);
    let colls = d.children(&["celer".into(), "collections".into()]).unwrap();
    let events = colls.iter().find(|n| n.name == "events").expect("events");
    assert_eq!((events.kind.as_str(), events.detail.as_deref()), ("collection", Some("200.000")));
    assert_eq!(events.obj.as_ref().unwrap().kind, "collection");
    let views = d.children(&["celer".into(), "views".into()]).unwrap();
    assert_eq!(names(&views), ["vip_customers"]);
    let fields = d.children(&["celer".into(), "collections".into(), "customers".into()]).unwrap();
    assert_eq!((fields[0].name.as_str(), fields[0].kind.as_str()), ("_id", "pkcolumn"));
    let address = fields.iter().find(|n| n.name == "address").unwrap();
    assert!(address.detail.as_deref().unwrap().starts_with("object"), "{address:?}");
    let indexes_folder = fields.last().unwrap();
    assert_eq!(indexes_folder.kind, "folder");
    let indexes = d.children(&indexes_folder.path).unwrap();
    let email = indexes.iter().find(|n| n.name == "email_1").expect("email_1");
    assert!(email.detail.as_deref().unwrap().contains("único"), "{email:?}");
    let ev_fields = d.children(&["celer".into(), "collections".into(), "events".into()]).unwrap();
    assert!(ev_fields.iter().any(|n| n.name == "items" && n.detail.as_deref() == Some("array")), "{ev_fields:?}");

    let customers = ObjectRef::new("celer", "", "customers", "collection");
    let cols = d.table_columns(&customers).unwrap();
    assert!(cols[0].primary_key && cols[0].name == "_id" && cols[0].type_name == "objectId");
    let email_col = cols.iter().find(|c| c.name == "email").unwrap();
    assert!(email_col.nullable && email_col.kind == ColKind::Text);
    assert_eq!(cols.iter().find(|c| c.name == "since").unwrap().kind, ColKind::Date);
    assert_eq!(d.qualified_name(&customers), "db.customers");
    assert_eq!(d.qualified_name(&ObjectRef::new("other", "", "a b", "collection")), "db.getSiblingDB(\"other\").getCollection(\"a b\")");

    // DDL as mongosh commands: indexes, validator, view pipeline.
    let ddl = d.ddl(&customers).unwrap();
    assert!(ddl.contains("db.createCollection(\"customers\")") && ddl.contains("db.customers.createIndex({\"email\":1}"), "{ddl}");
    let ddl = d.ddl(&ObjectRef::new("celer", "", "validated", "collection")).unwrap();
    assert!(ddl.contains("$jsonSchema"), "{ddl}");
    let ddl = d.ddl(&ObjectRef::new("celer", "", "vip_customers", "view")).unwrap();
    assert!(ddl.contains("db.createView(\"vip_customers\", \"customers\", [{\"$match\""), "{ddl}");
    let comp = d.completion("celer").unwrap();
    let c = comp.tables.iter().find(|t| t.name == "customers").unwrap();
    assert!(c.columns.contains(&"email".to_string()) && c.columns[0] == "_id");

    // Queries: filter, projection, sort; types; nested values as JSON.
    let (cols, rows) = all_rows(&mut d, "db.customers.find({ age: { $gte: 30 } }, { name: 1 }).sort({ name: 1 })");
    assert_eq!(cols.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["_id", "name"]);
    assert_eq!(rows.iter().map(|r| txt(&r[1])).collect::<Vec<_>>(), ["Ana", "Luis"]);
    let rs = result_set(&mut d, "db.customers.findOne({ name: 'Ana' })");
    let at = |name: &str| rs.columns.iter().position(|c| c.name == name).unwrap();
    assert_eq!(txt(&rs.rows[0][at("_id")]), "65a1b2c3d4e5f60718293a01");
    assert_eq!(txt(&rs.rows[0][at("since")]), "2024-01-31 10:00:00");
    assert_eq!(rs.columns[at("since")].kind, ColKind::Date);
    assert_eq!(txt(&rs.rows[0][at("address")]), r#"{"city":"Madrid","zip":"28001"}"#);
    assert_eq!(rs.columns[at("tags")].kind, ColKind::Other);
    assert!(matches!(rs.rows[0][at("vip")], Cell::Bool(true)) && matches!(rs.rows[0][at("age")], Cell::Int(31)));
    let rs = result_set(&mut d, "db.customers.find({ _id: ObjectId('65a1b2c3d4e5f60718293a02') })");
    assert_eq!(txt(&rs.rows[0][rs.columns.iter().position(|c| c.name == "balance").unwrap()]), "10.50");
    assert_eq!(scalar(&mut d, "db.events.countDocuments({ kind: 'buy' })"), "50000");
    assert_eq!(scalar(&mut d, "db.events.find({ 'user.country': 'PT' }).count()"), "66667");
    assert_eq!(all_rows(&mut d, "db.events.distinct('kind')").1.len(), 4);
    let (_, groups) = all_rows(&mut d, "db.events.aggregate([{ $group: { _id: '$kind', n: { $sum: 1 } } }, { $sort: { _id: 1 } }])");
    assert_eq!(groups.iter().map(|r| format!("{}={}", txt(&r[0]), txt(&r[1]))).collect::<Vec<_>>(), ["buy=50000", "click=50000", "login=50000", "view=50000"]);

    // Paging: 200,000 documents through fetch, in order, none lost or repeated.
    let t0 = Instant::now();
    let out = d.execute("db.events.find({}, { kind: 1 }).sort({ _id: 1 })", 1000).unwrap();
    assert!(out.results[0].has_more && out.results[0].rows.len() == 1000);
    let mut n = out.results[0].rows.len() as i64;
    let mut last = txt(&out.results[0].rows[999][0]);
    loop {
        let f = d.fetch(5000).unwrap();
        if let Some(r) = f.rows.last() {
            assert_eq!(txt(&f.rows[0][0]).parse::<i64>().unwrap(), last.parse::<i64>().unwrap() + 1);
            last = txt(&r[0]);
        }
        n += f.rows.len() as i64;
        if !f.has_more {
            break;
        }
    }
    println!("mongo: 200.000 documentos en {:?}", t0.elapsed());
    assert_eq!((n, last.as_str()), (200_000, "199999"));
    assert!(d.fetch(10).is_err(), "the cursor is closed at its end");
    // A second open result in one script is cut, the first stays open; a new statement closes it.
    let out = d.execute("db.events.find().sort({ _id: 1 }); db.events.countDocuments({}); db.events.find()", 10).unwrap();
    assert_eq!(out.results.len(), 3);
    assert!(out.results[0].has_more && !out.results[2].has_more && out.messages.iter().any(|m| m.contains("cortado")), "{:?}", out.messages);
    assert_eq!(txt(&d.fetch(5).unwrap().rows[0][0]), "10");
    d.execute("db.customers.find()", 10).unwrap();
    assert!(d.fetch(10).is_err());

    // use, show.
    d.execute("use admin", 10).unwrap();
    assert_eq!(d.current_database().unwrap(), "admin");
    d.use_database("celer").unwrap();
    assert!(all_rows(&mut d, "show collections").1.iter().any(|r| txt(&r[0]) == "events"));
    assert!(d.execute("db.customers.find({ name: }", 10).is_err());
    assert!(d.execute("db.customers.mapReduce()", 10).is_err());

    // CRUD and the grid's edits by _id.
    let _ = d.execute("db.celer_tmp.drop()", 1);
    let out = d.execute("db.celer_tmp.insertOne({ _id: ObjectId('65a1b2c3d4e5f60718293aff'), name: 'x', n: 1 })", 1).unwrap();
    assert_eq!(out.results[0].rows_affected, Some(1));
    let out = d.execute("db.celer_tmp.insertMany([{ name: 'a', n: 2 }, { name: 'b', n: 3 }, { name: 'c', n: 4, sub: { k: [1, 2] } }])", 1).unwrap();
    assert_eq!(out.results[0].rows_affected, Some(3));
    let out = d.execute("db.celer_tmp.updateOne({ _id: ObjectId('65a1b2c3d4e5f60718293aff') }, { $set: { name: 'edited', when: ISODate('2026-12-01T00:00:00Z') } })", 1).unwrap();
    assert_eq!(out.results[0].rows_affected, Some(1));
    assert_eq!(scalar(&mut d, "db.celer_tmp.find({ name: 'edited' }, { _id: 0, when: 1 })"), "2026-12-01 00:00:00");
    assert_eq!(d.execute("db.celer_tmp.updateMany({ n: { $gte: 2 } }, { $inc: { n: 10 } })", 1).unwrap().results[0].rows_affected, Some(3));
    assert_eq!(d.execute("db.celer_tmp.replaceOne({ name: 'a' }, { name: 'A', n: 0 })", 1).unwrap().results[0].rows_affected, Some(1));
    assert!(d.execute("db.celer_tmp.updateOne({}, { name: 'no operators' })", 1).is_err());
    d.execute("db.celer_tmp.createIndex({ name: 1, n: -1 }, { unique: true })", 1).unwrap();
    assert!(all_rows(&mut d, "db.celer_tmp.getIndexes()").1.len() == 2);
    assert!(d.execute("db.celer_tmp.insertOne({ name: 'A', n: 0 })", 1).unwrap_err().to_string().contains("E11000"));
    d.execute("db.celer_tmp.dropIndex('name_1_n_-1')", 1).unwrap();
    assert_eq!(d.execute("db.celer_tmp.deleteOne({ _id: ObjectId('65a1b2c3d4e5f60718293aff') })", 1).unwrap().results[0].rows_affected, Some(1));
    assert_eq!(d.execute("db.celer_tmp.deleteMany({})", 1).unwrap().results[0].rows_affected, Some(3));
    d.execute("db.celer_tmp.drop()", 1).unwrap();
    assert!(!d.collection_names_for_test("celer").contains(&"celer_tmp".to_string()));
    assert!(d.ping().is_ok());
}

/// A JSON export writes whole documents in Extended JSON (nested values, ObjectId, dates, Decimal128 kept); a column
/// of int and long values is a long column, so the viewer's edit keeps a NumberLong a long; the structure lists every
/// field but _id as optional, with a mixed number type as its widest type.
#[test]
fn mongo_export_and_types() {
    let Some(mut d) = mongo(false) else { return };
    let _guard = watchdog("mongo_export_and_types", 300);
    // Eva as seed-mongo.js has her (an edit made by hand in the viewer may have changed her).
    d.execute("db.customers.updateOne({ _id: ObjectId('65a1b2c3d4e5f60718293a03') }, { $set: { name: 'Eva', age: NumberLong(28) } })", 1).unwrap();
    let path = std::env::temp_dir().join(format!("celer-mongo-export-{}.json", std::process::id()));
    let o = crate::export::ExportOptions { format: "json".into(), path: path.to_string_lossy().into(), ..Default::default() };
    let n = crate::export::export(&mut d, "db.customers.find({}).sort({ _id: 1 })", &o, DbKind::Mongo, &|_| {}, &|| false).unwrap();
    assert_eq!(n, 3);
    let text = std::fs::read_to_string(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let docs: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert_eq!(docs[0]["address"]["city"], "Madrid", "{text}");
    assert_eq!(docs[0]["tags"], serde_json::json!(["a", "b"]));
    assert_eq!(docs[0]["_id"]["$oid"], "65a1b2c3d4e5f60718293a01");
    assert_eq!(docs[0]["since"]["$date"], "2024-01-31T10:00:00Z");
    assert_eq!(docs[1]["balance"]["$numberDecimal"], "10.50");
    assert!(docs[2].get("email").is_none(), "a missing field stays missing: {text}");
    // The flag is the export's only: a later query is a grid again.
    assert!(all_rows(&mut d, "db.customers.find({})").0.len() > 1);

    let (cols, _) = all_rows(&mut d, "db.customers.find({})");
    assert_eq!(cols.iter().find(|c| c.name == "age").unwrap().type_name, "long");
    d.execute("db.celer_tmp_types.insertOne({ _id: 1, age: NumberLong(28) })", 1).unwrap();
    d.execute("db.celer_tmp_types.updateOne({ _id: 1 }, { $set: { age: NumberLong(\"29\") } })", 1).unwrap();
    let (_, rows) = all_rows(&mut d, "db.celer_tmp_types.aggregate([{ $project: { t: { $type: '$age' } } }])");
    assert!(matches!(&rows[0][1], Cell::Text(t) if t == "long"), "{rows:?}");
    d.execute("db.celer_tmp_types.drop()", 1).unwrap();

    let obj = crate::model::ObjectRef::new("celer", "", "events", "collection");
    let fields = d.table_columns(&obj).unwrap();
    let score = fields.iter().find(|c| c.name == "score").unwrap();
    assert_eq!((score.type_name.as_str(), score.nullable), ("double", true), "{score:?}");
    assert!(!fields.iter().find(|c| c.name == "_id").unwrap().nullable);
}

/// A read-only connection refuses every write (driver and the core's check) and still reads; the MCP filter only
/// lets single reads through.
#[test]
fn mongo_read_only() {
    let Some(mut d) = mongo(true) else { return };
    let cfg = ConnConfig { read_only: true, ..mongo_cfg().unwrap() };
    for sql in [
        "db.customers.insertOne({ x: 1 })",
        "db.customers.find(); db.customers.deleteMany({})",
        "db.customers.aggregate([{ $out: 'copy' }])",
        "db.runCommand({ drop: 'customers' })",
        "db.customers.createIndex({ x: 1 })",
        "db.dropDatabase()",
    ] {
        let e = d.execute(sql, 10).unwrap_err().to_string();
        assert!(e.contains("solo lectura"), "{sql}: {e}");
        assert!(crate::check_read_only(&cfg, sql).is_err(), "{sql}");
    }
    assert_eq!(scalar(&mut d, "db.customers.countDocuments({})"), "3");
    assert!(crate::check_read_only(&cfg, "db.customers.find({ name: 'Ana' })").is_ok());
    assert!(crate::mcp::check_read_query("db.customers.find()", DbKind::Mongo).is_ok());
    assert!(crate::mcp::check_read_query("db.customers.updateOne({}, { $set: { a: 1 } })", DbKind::Mongo).is_err());
    assert!(crate::mcp::check_write_statement("db.customers.deleteOne({})", DbKind::Mongo).is_err());
}

/// Cancel and the core's deadline stop a slow query on the server (killOp by the session's comment), and the
/// session answers again.
#[test]
fn mongo_cancel() {
    let Some(mut d) = mongo(false) else { return };
    let _guard = watchdog("mongo_cancel", 120);
    let slow = "db.events.find({ $where: 'sleep(10) || false' })";
    let cancel = d.canceller();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(800));
        cancel();
    });
    let t0 = Instant::now();
    let r = d.execute(slow, 10);
    t.join().unwrap();
    let e = r.err().map(|e| e.to_string()).unwrap_or_default();
    assert_eq!(e, "Consulta cancelada");
    assert!(t0.elapsed() < Duration::from_secs(15), "cancelar tardó {:?}", t0.elapsed());
    assert_eq!(scalar(&mut d, "db.customers.countDocuments({})"), "3");
    let t0 = Instant::now();
    let cancel = d.canceller();
    let r = crate::session::with_deadline(cancel, 2, || d.execute(slow, 10));
    assert_eq!(r.err().as_deref(), Some(crate::session::timeout_error(2).as_str()));
    assert!(t0.elapsed() < Duration::from_secs(17), "el tiempo máximo tardó {:?}", t0.elapsed());
    assert_eq!(scalar(&mut d, "db.customers.countDocuments({})"), "3");
    // No operation of the session is left running on the server.
    std::thread::sleep(Duration::from_millis(500));
    let left = d.execute("db.getSiblingDB('admin').aggregate([{ $currentOp: {} }, { $match: { 'command.filter.$where': { $exists: true } } }])", 10).unwrap();
    assert!(left.results[0].rows.is_empty(), "{:?}", left.results[0].rows);
}
