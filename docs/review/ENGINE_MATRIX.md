# Engine matrix: every change is tested on every database type

Rule: any implementation, fix or review that touches behaviour reachable from a connection (queries, results, grid,
editing, filters, export/import, explorer, DDL, generated SQL, connections, reconnection, cancel, transactions, AI
schema, MCP, library runs) is tested **live on every engine below**, not only on the one in the issue. A test report
lists each engine with ✅ / ❌ / ⚠️ not applicable (and why). "Not tested on X" is a failure to report, not a pass.

| Engine | Where it runs | From Windows (desktop app) | Cargo integration test env |
|---|---|---|---|
| PostgreSQL 17 | WSL `celer-pg` · or `dev\testdb-postgres.ps1` | `localhost:15432` celer/celer db `celer` (portable: 54329) | `CELER_PG_TEST` |
| MySQL 8.4 | WSL `celer-mysql` | `localhost:33306` celer/celer db `celer` | `CELER_MYSQL_TEST` (run 1) |
| MariaDB 11.4 | WSL `celer-mariadb` · or `dev\testdb-mysql.ps1` | `localhost:33307` celer/celer (portable: 33069) | `CELER_MYSQL_TEST` (run 2) |
| SQL Server 2022 | WSL `celer-mssql` | `localhost:1433` sa/`Celer_Test_2026!` db `celerdemo` | `CELER_MSSQL_TEST` |
| Informix over DRDA (IBM CLI) | WSL `celer-ifx` | `localhost:9089` informix/in4mix db `celerdemo` | `CELER_INFORMIX_TEST` |
| Informix over JDBC (bridge) | WSL `celer-ifx` | `localhost:9088` server `informix` | `CELER_INFORMIX_JDBC_TEST` |
| MongoDB 8 (non-relational) | WSL `celer-mongo` | `localhost:27027` celer/celer (authSource `admin`) db `celer` | `CELER_MONGO_TEST` (a `mongodb://` URI) |
| SQLite | embedded | any `.db` file; browser preview uses it (`src/demo.ts`) | unit tests |
| Generic ODBC | Windows ODBC DSN to any engine above; in WSL, psqlODBC to `celer-pg` | e.g. a PostgreSQL/MySQL ODBC DSN | `CELER_ODBC_TEST` (connection string) + `CELER_ODBC_LIB` (driver manager), set by `engines.sh` |

SSH tunnels: the WSL bastion `celer-sshd` (`localhost:2222`, celer/celer or the key `~/celer-drivers/ssh/id_ed25519`)
reaches every server engine by its container name (`celer-pg:5432`, `celer-mysql:3306`, `celer-mariadb:3306`,
`celer-mssql:1433`, `celer-ifx:9088/9089`, `celer-mongo:27017`), which only resolves inside Docker: through the tunnel is the only way.
`CELER_SSH_TEST` (engines.sh) runs the tunnel tests; `docker restart celer-sshd` drops every tunnel.

Informix is shared: no test restarts or kills `celer-ifx`. `informix_jdbc_row_history` probes the server's CDC reader
first and, when it does not read a short history whole, switches the logical log and retries (five rounds with a growing pause, then the
test fails naming each probe's log and result). Before the probe and between rounds it ends (`onmode -z`) the sessions
left holding a CDC session nobody reads, which keep the reader stuck: only the run's own read connections once their
read returned, and anyone's older than any read lasts (240 s); a read still running elsewhere is never touched. Restarting (that test, as a last resort) and killing the server
(`informix_jdbc_row_history_after_fast_recovery`) need `CELER_INFORMIX_KILLABLE=1` with `CELER_INFORMIX_CONTAINER`, a
container the run owns: `engines.yml` sets both for its own; `engines.sh` never sets the first.
`CELER_INFORMIX_STALE_READER=1` leaves the reader at the current log's tail before the probe, to exercise that recovery.

Seeds (`dev\wsl.ps1 db seed`): `dev/seed-postgres.sql`, `seed-mysql.sql` (MySQL and MariaDB), `seed-mssql.sql`,
`seed-informix.sql`, `seed-mongo.js` (mongosh: `customers`, the 200k-document `events` with nested fields and arrays,
the view `vip_customers`, the validated `validated`). MongoDB speaks mongosh statements, not SQL: SQL-only features
(generated SQL, foreign keys, row history, transactions) are ⚠️ not applicable there and the report says so. Azure SQL / Synapse cannot be run locally: check the dialect branches in code and say so.

## How to run it
- Cargo tests on every engine: `powershell -ExecutionPolicy Bypass -File dev\wsl.ps1 test -Ref <branch>`
  (starts the containers if needed). On GitHub: `gh workflow run engines.yml --ref <branch>` for SQL Server + Informix.
- In the app: `dev\wsl.ps1 db up`, then `dev\run-desktop.ps1 -Slot <n> -Ref origin/<branch>`: a build of that branch
  in its own worktree (`D:\celer-slots\<n>`), target, data folder (`D:\celer-devdata-slot<n>`) and DevTools port
  (9333+n), with one connection per row of the table already in it (`dev/devdata-connections.mjs`; `-Engines` resets
  them). Several slots run side by side; the Windows checkout is never switched. Walk the feature on each engine,
  taking a screenshot per engine into `review-out/<topic>/`.
- Driving it: `node dev/cdp.mjs --slot <n> windows | eval -h "<js>" | shot | click | drag | key …`, with
  `--window <label|title>` for a torn-off window; in-page helpers in `dev/cdp-helpers.js`; `connect`, `connectAll`
  and `watchErrors` in `dev/cdp-lib.mjs` for scripted checks across windows.
- Shared engines: tables a check creates carry its slot or topic in the name, and seeded data is read-only (re-seed
  with `dev\wsl.ps1 db seed` if a check had to change it). `engines.sh test` runs every engine to the end and prints
  a per-engine summary; a failure there is reported with its module, never as "the same as main" without checking.
- Engine-specific SQL the UI writes is checked per dialect in `dev/engine-sql.ts` and `src-tauri/src/engine_tests.rs`:
  a change to generated SQL extends both.
