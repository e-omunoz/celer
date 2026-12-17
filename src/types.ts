import { defaultGibPrefs, type GibPrefs } from "./gib/prefs.ts";
import type { BuiltinTheme, CustomTheme } from "./themes";

export type Cell = null | boolean | number | string;

export type ColKind = "number" | "text" | "bool" | "date" | "binary" | "other";

export interface ColumnInfo {
  name: string;
  typeName: string;
  kind: ColKind;
}

export interface ResultSet {
  columns: ColumnInfo[];
  rows: Cell[][];
  hasMore: boolean;
  rowsAffected: number | null;
}

export interface ExecOutput {
  results: ResultSet[];
  messages: string[];
  elapsedMs: number;
  inTransaction: boolean;
}

export interface FetchOutput {
  rows: Cell[][];
  hasMore: boolean;
  extra: ResultSet[];
  /** Server messages that came with these rows (SQL Server: PRINT between two results). */
  messages?: string[];
}

export type DbKind = "postgres" | "mysql" | "mssql" | "sqlite" | "informix" | "mongo" | "odbc";

export const ENGINES: { kind: DbKind; label: string; hint: string; port: number | null; user: string; color: string }[] = [
  { kind: "postgres", label: "PostgreSQL", hint: "Nativo · también CockroachDB, Timescale, Supabase", port: 5432, user: "postgres", color: "#336791" },
  { kind: "mysql", label: "MySQL / MariaDB", hint: "Nativo · también TiDB, PlanetScale", port: 3306, user: "root", color: "#C0765A" },
  { kind: "mssql", label: "SQL Server", hint: "TDS nativo · autenticación SQL y Windows", port: 1433, user: "sa", color: "#CC2927" },
  { kind: "sqlite", label: "SQLite", hint: "Embebido · un fichero o en memoria", port: null, user: "", color: "#4F8FBF" },
  { kind: "informix", label: "Informix", hint: "JDBC o Client SDK (SQLI), IBM CLI (DRDA)", port: 9088, user: "informix", color: "#4B6EAF" },
  { kind: "mongo", label: "MongoDB", hint: "Nativo · documentos, URI mongodb:// o mongodb+srv://", port: 27017, user: "", color: "#47A248" },
  { kind: "odbc", label: "ODBC", hint: "Cualquier origen de datos ODBC", port: null, user: "", color: "#7C8796" },
];

export function engineOf(kind: DbKind | undefined) {
  return ENGINES.find((engine) => engine.kind === kind) ?? ENGINES[ENGINES.length - 1];
}

export interface ConnConfig {
  id: string;
  name: string;
  kind: DbKind;
  host: string;
  port: number | null;
  instance: string;
  database: string;
  user: string;
  password?: string | null;
  savePassword: boolean;
  integratedAuth: boolean;
  /** "" (user and password, or Windows) | entra-auto | entra-password | entra-sp | entra-cli | entra-token: Microsoft Entra ID (connForm.ts ENTRA_METHODS). */
  authMethod?: string;
  /** Entra ID: tenant (id or domain); empty: any work or school account. */
  entraTenant?: string;
  /** Entra ID: application (client) id; empty: the public client of Azure CLI. */
  entraClientId?: string;
  encryption: string;
  trustCert: boolean;
  /** Informix: "auto" (Client SDK if installed, else JDBC) | "jdbc" | "sqli" (Client SDK, ODBC) | "drda" (IBM CLI). */
  informixMode: string;
  odbcConnStr: string;
  extra: string;
  color: string;
  /**
   * Confirmations before dangerous statements, the MCP's write cap and stricter transaction warnings. Always true for
   * the "prod" environment and false for the other built-in ones (src/environment.ts); a custom one keeps its own.
   */
  production: boolean;
  /** "" (none) | dev | test | staging | prod | custom: colours the consoles, tabs and explorer node (environment.ts). */
  environment?: string;
  /** A custom environment's name and colour. */
  envLabel?: string;
  envColor?: string;
  readOnly: boolean;
  folder: string;
  filePath: string;
  /** Statements run on every new session right after connecting (SET search_path…, SET LOCK_TIMEOUT…). */
  startupSql?: string;
  /** Keepalive: the server ends sessions idle this many minutes, and Celer checks idle ones a bit before (0: off). */
  keepaliveMin?: number;
  /** SSH tunnel to the server (network engines only). Absent: none. */
  ssh?: SshConfig;
}

/** How a connection reaches its server through an SSH bastion (src-tauri/src/ssh.rs). */
export interface SshConfig {
  enabled: boolean;
  host: string;
  port: number | null;
  user: string;
  /** "password" | "key" (a file or a pasted key, with its passphrase) | "agent" (ssh-agent, Pageant, OpenSSH agent). */
  auth: string;
  /** Private key file; empty when the key is pasted (it is kept in the credential store). */
  keyPath: string;
  /** Jump hosts in the order they are crossed: "user@host:port" (user and port optional). */
  jumps: string[];
  /** Secrets: only on their way to the credential store ("" or absent = keep the saved one). */
  password?: string | null;
  passphrase?: string | null;
  privateKey?: string | null;
}

/** An SSH server's host key shown to the user before trusting it. */
export interface SshHostKeyInfo {
  host: string;
  port: number;
  keyType: string;
  /** SHA256:… as OpenSSH shows it (ssh-keygen -lf). */
  fingerprint: string;
}

export function emptySsh(): SshConfig {
  return { enabled: false, host: "", port: 22, user: "", auth: "password", keyPath: "", jumps: [] };
}

export interface ConnSummary extends ConnConfig {
  hasPassword: boolean;
  /** Which SSH secrets the credential store keeps (only for connections with a tunnel). */
  sshSaved?: { password: boolean; passphrase: boolean; key: boolean };
}

export interface MetaNode {
  name: string;
  kind: string;
  detail?: string | null;
  path: string[];
  leaf: boolean;
  obj?: ObjectRef | null;
}

export interface ObjectRef {
  database: string;
  schema: string;
  name: string;
  kind: string;
}

/** A foreign key of a schema, read with all the others in one catalog query (E-R diagram). Names unquoted. */
export interface SchemaForeignKey {
  name: string;
  table: ObjectRef;
  columns: string[];
  target: ObjectRef;
  targetColumns: string[];
}

export interface TableColumn {
  name: string;
  typeName: string;
  nullable: boolean;
  primaryKey: boolean;
  identity: boolean;
  default?: string | null;
  kind: ColKind;
}

export interface CompletionTable {
  schema: string;
  name: string;
  columns: string[];
}

export interface CompletionSchema {
  tables: CompletionTable[];
}

export interface HistoryEntry {
  sql: string;
  connId: string;
  connName: string;
  database: string;
  at: number;
  elapsedMs: number;
  ok: boolean;
  rows: number | null;
}

export interface SessionInfo {
  sessionId: string;
  database: string;
  serverInfo: string;
  /** Time to get the session ready (login, or taking a free connection of the same settings). */
  connectMs: number;
  /** A free connection of the same settings was taken instead of logging in again. */
  reused: boolean;
  /** The driver and protocol in a few words ("nativo", "IBM CLI (DRDA)", "ODBC · PostgreSQL Unicode"), for reports. */
  driver?: string;
}

/** How a session should start: right in a database and transaction mode (no extra round trips afterwards). */
export interface OpenSessionOptions {
  database?: string;
  autocommit?: boolean;
}

/** One step of "Probar conexión", timed. */
export interface ConnTestStep {
  /** resolve | tcp | tls | login | database; ssh | forward through an SSH tunnel */
  id: string;
  label: string;
  status: "ok" | "failed" | "skipped";
  ms: number;
  detail: string;
}

/** "Probar conexión": the steps, the way Celer reached the server and, when it failed, what to do. */
export interface ConnTestReport {
  ok: boolean;
  steps: ConnTestStep[];
  /** Driver and protocol used ("TDS nativo · TLS obligatorio", "Automático → SQLI por JDBC · Java 21…"). */
  route: string;
  serverInfo: string;
  totalMs: number;
  /** The driver's error as it came (it may carry a code: INFORMIX_GUIDE:…, JDBC_SETUP:…). */
  error: string;
  /** What the error means and what to do, in plain words ("" when Celer does not know). */
  hint: string;
}

/** A session checked (and reconnected if it had dropped). */
export interface SessionHealth {
  ok: boolean;
  /** The connection had dropped and a new one took its place. */
  reconnected: boolean;
  /** What the session had and lost with the old connection ("" if nothing): transaction, #temp tables, SET… */
  lost: string;
  ms: number;
  error: string;
}

export interface ExportOptions {
  format: "csv" | "tsv" | "json" | "sql" | "markdown" | "html" | "xml" | "xlsx";
  sqlBatch?: number;
  path: string;
  delimiter: string;
  header: boolean;
  bom: boolean;
  tableName: string;
  nullText: string;
  /** The grid's column order (src/columnOrder.ts); the core applies it only to the columns it was made for. */
  columnOrder?: { names: string[]; order: number[] } | null;
}

/** "system" or a built-in theme (src/themes.ts, BUILTIN_THEMES). */
export type ThemeName = "system" | BuiltinTheme;
/** A built-in theme, "system", or a custom theme ("custom:<id>", src/themes.ts). */
export type ThemeChoice = ThemeName | `custom:${string}`;

export const ACCENTS = [
  { name: "Clay", value: "#D97757" },
  { name: "Ember", value: "#F26B1D" },
  { name: "Blue", value: "#3B82F6" },
  { name: "Teal", value: "#14B8A6" },
  { name: "Violet", value: "#8B5CF6" },
  { name: "Green", value: "#22C55E" },
] as const;

export interface Settings {
  theme: ThemeChoice;
  /** With the theme "Seguir al sistema": the theme for the system's light mode and for its dark mode. */
  systemLight: ThemeChoice;
  systemDark: ThemeChoice;
  /** The user's own themes (Ajustes › Apariencia › Editor de tema). */
  customThemes: CustomTheme[];
  accent: string;
  fontSize: number;
  editorFontSize: number;
  pageSize: number;
  ibmDriverPath: string;
  /** Java for Informix over JDBC: an executable or a JRE/JDK folder (empty: found on its own). */
  javaPath: string;
  /** Informix JDBC driver: a jar or a folder with one (empty: DBeaver's or the one Celer downloaded). */
  informixJdbcPath: string;
  sidebarWidth: number;
  inspectorWidth: number;
  editorRatio: number;
  density: "compact" | "comfortable";
  zebra: boolean;
  confirmMutations: boolean;
  aiModel: string;
  /** The start-up guide was completed or skipped. */
  onboarded: boolean;
  /** Look for a new release on start-up (and every few hours). */
  checkUpdates: boolean;
  /** A release the user chose to skip: no reminders until a newer one appears. */
  skippedVersion: string;
  /** The user's live templates (they replace built-in ones with the same name). */
  snippets: Snippet[];
  /** Ask for the values of :name, ? and ${name} parameters before running. */
  askParams: boolean;
  /** On every connection, confirm a DELETE or UPDATE without WHERE. */
  confirmNoWhere: boolean;
  /** Animations: follow the system setting, keep them to a minimum, or always on. */
  motion: "system" | "reduce" | "full";
  /** Shortcuts the user changed, per command id (keymap.ts); an empty list leaves the command without one. */
  keymap: Record<string, string[]>;
  /** Explorer: folders the user created, shown even when empty ("/" between nested levels: "Clientes/Egarsat"). */
  connFolders: string[];
  /** Explorer: folders shown closed. */
  collapsedFolders: string[];
  /** Explorer: connections in the order they were placed (manual) or by name. */
  connSort: "manual" | "alpha";
  /** Explorer: favourite connections (a star, and the "Favoritas" section on top). */
  favoriteConns: string[];
  /** Explorer: the connections connected to last, newest first. */
  recentConns: { id: string; at: number }[];
  /** Manual transactions: seconds open before the console's indicator turns amber, then red (src/txWatch.ts). */
  txWarnSecs: number;
  txAlertSecs: number;
  /** The same on production connections (stricter). */
  txProdWarnSecs: number;
  txProdAlertSecs: number;
  /** A reminder (Gib, or a notice when he is off) once a transaction passes the red threshold, and again each time. */
  txRemind: boolean;
  // ---- Editor
  /** Editor font family (empty: Celer's monospace). */
  editorFont: string;
  /** Spaces per indentation level and tab width. */
  tabSize: number;
  /** Tab inserts spaces (true) or a tab character. */
  indentSpaces: boolean;
  wordWrap: boolean;
  lineNumbers: boolean;
  /** Completion list while typing (Ctrl+Space always opens it). */
  autocomplete: boolean;
  /** Milliseconds after the last key before the completion list opens. */
  autocompleteDelay: number;
  /** Case of the keywords the editor writes (completion and «Formatear SQL»). */
  keywordCase: KeywordCase;
  // ---- Results
  /** How a NULL cell reads in the grid. */
  nullText: string;
  /** Dates in the grid: as the server sends them, or day/month/year. */
  dateFormat: DateFormat;
  /** Numbers in the grid: as they come, or with a thousands separator. */
  numberFormat: NumberFormat;
  /** Characters of a value drawn in a grid cell (the whole value is in the value panel and in copies). */
  maxCellChars: number;
  /** What Ctrl+C copies from the grid. */
  copyFormat: CopyFormatSetting;
  // ---- Execution
  /** Seconds a console statement may run before Celer cancels it (0: no limit). */
  queryTimeout: number;
  /** New consoles start in auto-commit (true) or in manual mode. */
  autocommitDefault: boolean;
  // ---- Window and tabs
  /** Reopen the tabs of the last session on start. */
  restoreSession: boolean;
  /** Opening a table: show its open tab, or always open a new one. */
  tableTabs: "reuse" | "new";
  // ---- History
  /** Queries kept in the history (newest first). */
  historyMax: number;
  /** Days a query stays in the history (0: no limit). */
  historyDays: number;
  // ---- Notifications
  /** Seconds a notice stays on screen (errors and notices with a button stay twice as long). */
  toastSeconds: number;
  /** Desktop notification when a query longer than this many seconds ends while Celer is in the background (0: off). */
  notifyAfter: number;
  /** Gib: how he looks and how present he is (Settings › Apariencia › Gib; src/gib/prefs.ts). */
  gib: GibPrefs;
}

export type KeywordCase = "upper" | "lower";
export type DateFormat = "iso" | "dmy";
export type NumberFormat = "plain" | "grouped";
export type CopyFormatSetting = "tsv" | "tsv-head" | "csv" | "markdown" | "json";

/** A live template for the SQL editor (see src/snippets.ts). */
export interface Snippet {
  name: string;
  description: string;
  body: string;
  /** The engine it is written for, as the user set it ("generic": standard SQL); else guessed from the body. */
  engine?: DbKind | "generic";
}

export interface UpdateInfo {
  current: string;
  latest: string;
  available: boolean;
  notes: string;
  publishedAt: string;
  htmlUrl: string;
  assetUrl: string;
  assetName: string;
  assetSize: number;
  sumsUrl: string;
  /** Installed with Celer Setup: the update installs itself and reopens Celer. */
  installed: boolean;
  /** setup: automatic, after «Actualizar» · portable / msi / other (macOS, Linux): the release page, nothing is run. */
  installKind: "setup" | "portable" | "msi" | "other";
}

export const defaultSettings: Settings = {
  theme: "dark",
  systemLight: "light",
  systemDark: "dark",
  customThemes: [],
  accent: "#D97757",
  fontSize: 13,
  editorFontSize: 13,
  pageSize: 500,
  ibmDriverPath: "",
  javaPath: "",
  informixJdbcPath: "",
  sidebarWidth: 280,
  inspectorWidth: 320,
  editorRatio: 0.45,
  density: "compact",
  zebra: true,
  confirmMutations: true,
  aiModel: "claude-opus-5-5",
  onboarded: false,
  checkUpdates: true,
  skippedVersion: "",
  snippets: [],
  askParams: true,
  confirmNoWhere: true,
  motion: "system",
  keymap: {},
  connFolders: [],
  collapsedFolders: [],
  connSort: "manual",
  favoriteConns: [],
  recentConns: [],
  txWarnSecs: 60,
  txAlertSecs: 300,
  txProdWarnSecs: 30,
  txProdAlertSecs: 120,
  txRemind: true,
  editorFont: "",
  tabSize: 2,
  indentSpaces: true,
  wordWrap: false,
  lineNumbers: true,
  autocomplete: true,
  autocompleteDelay: 100,
  keywordCase: "upper",
  nullText: "NULL",
  dateFormat: "iso",
  numberFormat: "plain",
  maxCellChars: 400,
  copyFormat: "tsv",
  queryTimeout: 0,
  autocommitDefault: true,
  restoreSession: true,
  tableTabs: "reuse",
  historyMax: 5000,
  historyDays: 0,
  toastSeconds: 4.5,
  notifyAfter: 0,
  gib: defaultGibPrefs,
};

export function emptyConn(kind: DbKind = "sqlite"): ConnConfig {
  const engine = engineOf(kind);
  const port = engine.port;
  return {
    id: "",
    name: "",
    kind,
    host: kind === "sqlite" ? "" : "localhost",
    port,
    instance: "",
    database: "",
    user: engine.user,
    password: "",
    savePassword: true,
    integratedAuth: false,
    encryption: kind === "mssql" ? "required" : kind === "mongo" ? "disable" : "login",
    trustCert: true,
    informixMode: "auto",
    odbcConnStr: "",
    extra: "",
    color: "",
    production: false,
    environment: "",
    envLabel: "",
    envColor: "",
    readOnly: false,
    folder: "",
    filePath: kind === "sqlite" ? "" : "",
  };
}

export interface JavaFound {
  path: string;
  major: number;
  version: string;
  /** settings | JAVA_HOME | DBeaver | PATH | Celer */
  source: string;
}

export interface JdbcFound {
  jars: string[];
  version: string;
  /** settings | DBeaver | Celer */
  source: string;
}

/** What Informix can connect with on this machine (Settings › Drivers). */
export interface InformixDrivers {
  cli: string | null;
  java: JavaFound[];
  javaUsed: JavaFound | null;
  javaMin: number;
  jdbc: JdbcFound[];
  jdbcUsed: JdbcFound | null;
  jdbcVersion: string;
  /** Informix ODBC drivers registered (the Client SDK's). */
  odbc: string[];
  sdkReady: boolean;
  /** The JDBC bridge is part of this build. */
  bridge: boolean;
  jreDownload: boolean;
}

export type McpLevel = "none" | "schema" | "read" | "write";

export interface McpConfig {
  enabled: boolean;
  maxRows: number;
  timeoutSecs: number;
  redactPattern: string;
  connections: Record<string, { level: McpLevel; maxRows?: number | null }>;
  /** «Controlar la aplicación» (#100): what an assistant may do in the running Celer. */
  appControl: { enabled: boolean; openTabs: boolean; writeLibrary: boolean; runOpened: boolean };
}

export interface McpAuditEntry {
  at: number;
  tool: string;
  connId?: string | null;
  connName?: string | null;
  detail?: string | null;
  ok: boolean;
  rows?: number | null;
  ms?: number | null;
  error?: string | null;
  /** Where the assistant ran: "Windows", "WSL (Ubuntu)"… (older entries: none). */
  client?: string | null;
  /** The MCP client program ("claude-code"…). */
  clientApp?: string | null;
}

export interface McpClientInfo {
  exePath: string;
  args: string[];
  claudeDesktopConfigPath: string;
  claudeDesktopConfigured: boolean;
  claudeCodeCommand: string;
  /** Claude Code on this system: "yes", "stale" (registered with another path) or "no". */
  claudeCodeRegistered: "yes" | "stale" | "no";
  /** Windows: the WSL section applies. */
  wslSupported: boolean;
}

/** A WSL distro as Settings › IA y MCP shows it (src-tauri/src/mcp_wsl.rs). */
export interface WslDistro {
  name: string;
  default: boolean;
  running: boolean;
  /** Looked into (it was running, or the user asked). */
  checked: boolean;
  interop: boolean | null;
  home: string;
  /** Where `claude` is in the distro ("" when not found). */
  claude: string;
  automountRoot: string;
  /** celer.exe as the distro sees it (/mnt/c/…). */
  exePath: string;
  command: string;
  registered: "yes" | "stale" | "no" | "unknown";
  registeredCommand: string;
  error: string;
}

export interface WslInfo {
  available: boolean;
  distros: WslDistro[];
  error: string;
  checkedAt: number;
}

/** The status bar's MCP indicator. */
export interface McpStatus {
  enabled: boolean;
  /** «Controlar la aplicación» is on. */
  appControl: boolean;
  clients: { name: string; place: string; state: "yes" | "stale" }[];
  /** The WSL distros have been read (it takes a moment after start). */
  wslChecked: boolean;
  lastCall: McpAuditEntry | null;
}

/** «Historial de la fila» (src-tauri/src/rowhistory.rs): the row asked for. */
export interface RowHistoryRequest {
  database: string;
  /** The table's owner (Informix's schema). */
  owner: string;
  table: string;
  /** The primary key, each column with its value as the grid shows it. */
  key: { column: string; value: string }[];
  /** The user agreed to turn on full row logging for the read only (and off again after it). */
  enableFullRowLogging: boolean;
}

export interface RowHistoryEvent {
  /** Log position (uniqid:0xoffset). */
  lsn: string;
  /** Commit time of the transaction, in Unix seconds. */
  time: number;
  /** The transaction, by the log position of its commit (the records' own number is a reused slot). */
  tx: string;
  uid: number | null;
  /** The user name of `uid` when a session of that user is connected now. */
  user: string | null;
  op: "insert" | "update" | "delete" | "truncate";
  /** One value per column of `RowHistory.columns` (null: NULL). */
  before: (string | null)[] | null;
  after: (string | null)[] | null;
}

export type RowHistoryStartReason = "oldestOnDisk" | "createdAfter" | "creationReplayed";

export interface RowHistory {
  status: "ok" | "unavailable" | "needsFullRowLogging";
  reason: string;
  columns: string[];
  /** Columns the CDC API does not send (TEXT, BYTE, BLOB…). */
  skipped: string[];
  events: RowHistoryEvent[];
  range: {
    firstLog: number;
    firstLogFilled: number | null;
    currentLog: number;
    fromLsn: string;
    readUntil: string;
    readAt: number;
    /** Why the read starts at `firstLog`: the oldest log on disk, after logs that filled before the table was created,
     * or after those that filled before the creation time Informix's fast recovery wrote. */
    startReason: RowHistoryStartReason;
    /** The oldest log still on disk. */
    oldestLog: number;
    /** For "createdAfter": the last log that filled before the table was created. */
    createdAfterLog: number | null;
  } | null;
  /** Why the history is not complete; empty when it is. */
  partial: string[];
  notes: string[];
  /** The read ended before the end of the log: no change seen says nothing about the row. */
  cutShort: boolean;
  /**
   * Changes committed before this time (epoch seconds) are not shown: Informix's fast recovery rewrote the table's
   * creation time, and what came before it may be a dropped table's. Null otherwise.
   */
  shownFrom: number | null;
  /** Full row logging stays on in the table, which the user did not agree to: why, and the command that turns it off. */
  leftOn: { reason: string; command: string } | null;
}
