// The connection form's rules, as pure functions (no store, no IPC) so they can be tested
// (dev/connform-check.ts): which fields apply to a connection, what is wrong with them, and filling the form from
// a JDBC URL.
import { emptyConn, engineOf, type ConnConfig, type DbKind } from "./types.ts";
import { parseJdbc, type JdbcInfo } from "./migrateParse.ts";
import { inlinePassword, withoutInlinePassword } from "./connTree.ts";
import { isMongoUri, mongoUriPassword, withoutMongoUriPassword } from "./mongo.ts";

const NETWORK: DbKind[] = ["postgres", "mysql", "mssql", "informix", "mongo"];

export const isNetwork = (kind: DbKind) => NETWORK.includes(kind);

/** Microsoft Entra ID sign-in methods (src-tauri/src/entra.rs). `secret`: the password field holds a secret. */
export const ENTRA_METHODS = [
  { value: "entra-auto", label: "Microsoft Entra ID · navegador", hint: "Abre el navegador para iniciar sesión (admite MFA) y recuerda la sesión.", secret: "" },
  { value: "entra-password", label: "Microsoft Entra ID · usuario y contraseña", hint: "No sirve si la cuenta exige MFA o acceso condicional.", secret: "Contraseña" },
  { value: "entra-sp", label: "Microsoft Entra ID · service principal", hint: "Aplicación con secreto de cliente: tenant, id de aplicación y secreto.", secret: "Secreto del cliente" },
  { value: "entra-cli", label: "Microsoft Entra ID · Azure CLI", hint: "Usa la sesión de «az login» de este equipo y la inicia si no la hay.", secret: "" },
  { value: "entra-token", label: "Microsoft Entra ID · token de acceso", hint: "Un token ya obtenido (caduca en torno a una hora).", secret: "Token de acceso" },
] as const;

/** The engines that sign in with Microsoft Entra ID. */
export const supportsEntra = (kind: DbKind) => kind === "mssql" || kind === "postgres" || kind === "mysql";

/** The connection signs in with Microsoft Entra ID. */
export const isEntra = (cfg: { kind: DbKind; authMethod?: string }) => supportsEntra(cfg.kind) && Boolean(cfg.authMethod?.startsWith("entra"));

/** The Entra method keeps a secret in the password field (so the connection may need it asked for). */
export const entraNeedsSecret = (method: string | undefined) => ENTRA_METHODS.some((m) => m.value === method && m.secret !== "");

/** The fields of the form that apply to this connection (the others are hidden, not disabled). */
export interface VisibleFields {
  file: boolean;
  odbc: boolean;
  /** MongoDB: the «URI de conexión» field (mongodb:// or mongodb+srv://), kept in odbcConnStr. */
  mongoUri: boolean;
  host: boolean;
  port: boolean;
  user: boolean;
  password: boolean;
  savePassword: boolean;
  integratedAuth: boolean;
  /** The «Inicio de sesión» selector (Microsoft Entra ID), and the fields of the chosen method. */
  entra: boolean;
  entraTenant: boolean;
  entraClient: boolean;
  /** What the chosen Entra method does ("" without one). */
  entraHint: string;
  userLabel: string;
  passwordLabel: string;
  database: boolean;
  instance: boolean;
  /** "Instancia" (SQL Server) or "INFORMIXSERVER". */
  instanceLabel: string;
  informixMode: boolean;
  encryption: boolean;
  trustCert: boolean;
  extra: boolean;
  /** The «Túnel SSH» section (network engines). */
  ssh: boolean;
  /** Why there is no SSH tunnel for this engine ("" when there is one). */
  sshNote: string;
}

export function visibleFields(cfg: ConnConfig): VisibleFields {
  const kind = cfg.kind;
  // MongoDB with a URI: the URI gives the servers, options and TLS; user, password and database still apply.
  const uri = kind === "mongo" && isMongoUri(cfg.odbcConnStr);
  const network = isNetwork(kind) && !uri;
  const entra = isEntra(cfg);
  const method = entra ? (cfg.authMethod ?? "") : "";
  const windows = kind === "mssql" && cfg.integratedAuth && !entra;
  // Generic ODBC: the user only when the connection string does not carry it. The password always has its field, so
  // it is kept in the credential store (a PWD= in the string is moved there on save).
  const odbcUser = kind === "odbc" && !/(^|;)\s*UID\s*=/i.test(cfg.odbcConnStr);
  const odbcPassword = kind === "odbc";
  const tls = kind === "postgres" || kind === "mysql" || kind === "mssql" || (kind === "mongo" && !uri);
  // Entra: a service principal and Azure CLI have no user; the others take it as the account (optional with the browser).
  const user = (kind === "mongo" && uri) || (network && !windows && method !== "entra-sp" && method !== "entra-cli" && !(method === "entra-token" && kind === "mssql")) || odbcUser;
  const password = (kind === "mongo" && uri) || (network && !windows && (!entra || entraNeedsSecret(method))) || odbcPassword;
  return {
    file: kind === "sqlite",
    odbc: kind === "odbc",
    mongoUri: kind === "mongo",
    host: network,
    port: network,
    user,
    password,
    savePassword: password,
    integratedAuth: kind === "mssql" && !entra,
    entra: supportsEntra(kind),
    entraTenant: entra && method !== "entra-token",
    entraClient: method === "entra-auto" || method === "entra-password" || method === "entra-sp",
    entraHint: ENTRA_METHODS.find((m) => m.value === method)?.hint ?? "",
    userLabel: kind === "mongo" ? "Usuario (opcional)" : method === "entra-auto" ? "Cuenta (opcional)" : method === "entra-password" ? "Cuenta de Entra ID" : kind === "mssql" || !entra ? "Usuario" : "Usuario (cuenta de Entra ID)",
    passwordLabel: ENTRA_METHODS.find((m) => m.value === method)?.secret || "Contraseña",
    database: network || uri,
    // DRDA has no INFORMIXSERVER: the IBM CLI reaches the database by host and port.
    instance: kind === "mssql" || (kind === "informix" && cfg.informixMode !== "drda"),
    instanceLabel: kind === "informix" ? "INFORMIXSERVER" : "Instancia",
    informixMode: kind === "informix",
    encryption: tls,
    trustCert: tls && cfg.encryption !== "off",
    // SQL Server and SQLite do not read "Parámetros extra".
    extra: kind === "postgres" || kind === "mysql" || kind === "informix" || (kind === "mongo" && !uri),
    ssh: network,
    sshNote:
      uri
        ? "Con una URI de MongoDB no hay túnel SSH: vacía la URI y usa servidor y puerto."
        : kind === "sqlite"
        ? "SQLite abre un fichero de este equipo: no hay servidor al que llegar por SSH."
        : kind === "odbc"
          ? "Con ODBC la conexión la abre el driver ODBC del origen de datos, no Celer: el túnel se configura en el DSN o con un túnel SSH externo."
          : "",
  };
}

/** One jump host as the core reads it (src-tauri/src/ssh.rs parse_hop): `user@host:port`, user and port optional. */
export function parseJump(text: string): { user: string; host: string; port: number } | null {
  const m = /^(?:([^@\s]+)@)?(\[[^\]\s]+\]|[^\s:@[\]]+|[0-9a-f]*:[0-9a-f:.]*)(?::(\d{1,5}))?$/i.exec(text.trim());
  if (!m) return null;
  const port = m[3] ? Number(m[3]) : 22;
  if (port < 1 || port > 65535) return null;
  return { user: m[1] ?? "", host: m[2].replace(/^\[(.*)\]$/, "$1"), port };
}

export type IssueField = "name" | "host" | "port" | "user" | "database" | "instance" | "filePath" | "odbcConnStr" | "extra" | "sshHost" | "sshPort" | "sshUser" | "sshKey" | "sshJumps";

/** Something wrong with a field: an error blocks saving and testing; a warning does not. */
export interface FieldIssue {
  field: IssueField;
  level: "error" | "warning";
  message: string;
  /** A one-click fix the form can offer ("Separar"). */
  fix?: Partial<ConnConfig>;
  fixLabel?: string;
}

/**
 * The problems of a connection's fields; `others` are the saved connections (for repeated names), `sshKeySaved`: the
 * credential store keeps a pasted SSH key for it.
 */
export function validateConn(cfg: ConnConfig, others: { id: string; name: string }[] = [], sshKeySaved = false): FieldIssue[] {
  const out: FieldIssue[] = [];
  const show = visibleFields(cfg);
  const error = (field: IssueField, message: string, fix?: Partial<ConnConfig>, fixLabel?: string) => out.push({ field, level: "error", message, fix, fixLabel });
  const warn = (field: IssueField, message: string, fix?: Partial<ConnConfig>, fixLabel?: string) => out.push({ field, level: "warning", message, fix, fixLabel });

  const name = cfg.name.trim().toLowerCase();
  if (name && others.some((other) => other.id !== cfg.id && other.name.trim().toLowerCase() === name)) {
    warn("name", "Ya hay otra conexión con este nombre.");
  }

  if (show.host) {
    const host = cfg.host.trim();
    if (!host) error("host", "Indica el servidor: un nombre o una dirección IP.");
    else if (/^jdbc:/i.test(host)) error("host", "Es una URL JDBC: pégala en «URL JDBC» y Celer rellena el formulario.");
    else if (/\s/.test(host)) error("host", "El servidor no puede llevar espacios.");
    else {
      const withPort = /^([^:\\[\]]+):(\d{1,5})$/.exec(host);
      const withInstance = /^([^\\]+)\\([^\\]+)$/.exec(host);
      if (withPort) {
        warn("host", `Parece que lleva el puerto (${withPort[2]}): va en «Puerto».`, { host: withPort[1], port: Number(withPort[2]) }, "Separar");
      } else if (withInstance && cfg.kind === "mssql") {
        warn("host", `Lleva la instancia (${withInstance[2]}): mejor en «Instancia».`, withInstanceName(cfg, withInstance[2], { host: withInstance[1] }), "Separar");
      } else if (withInstance) {
        error("host", "El servidor no puede llevar «\\»: escribe solo el nombre o la IP.");
      }
    }
  }

  if (show.port && cfg.port !== null && cfg.port !== undefined) {
    const port = cfg.port;
    if (!Number.isInteger(port) || port < 1 || port > 65535) error("port", "El puerto es un número entero entre 1 y 65535.");
    // A port wins over the instance (as in mssql-jdbc): 1433 with an instance is usually the default left behind.
    else if (cfg.kind === "mssql" && cfg.instance.trim() && port === engineOf("mssql").port) {
      warn("port", "Con instancia y el puerto 1433 conecta a ese puerto, no al de la instancia. Déjalo vacío y SQL Server Browser da el suyo.", { port: null }, "Vaciar");
    }
  }

  if (show.user && isNetwork(cfg.kind) && cfg.kind !== "mongo" && !cfg.user.trim()) error("user", "Indica el usuario.");

  if (cfg.kind === "mongo") {
    const text = cfg.odbcConnStr.trim();
    if (text && !isMongoUri(text)) error("odbcConnStr", "La URI de MongoDB empieza por mongodb:// o mongodb+srv://.");
    const found = text ? mongoUriPassword(text) : null;
    if (found !== null) {
      warn("odbcConnStr", "La URI lleva la contraseña: guárdala en «Contraseña» (almacén de credenciales), no en claro.", { odbcConnStr: withoutMongoUriPassword(text), password: found }, "Mover a «Contraseña»");
    }
    if (isMongoUri(cfg.host)) warn("host", "Es una URI de MongoDB: va en «URI de conexión».", { host: "localhost", odbcConnStr: cfg.host.trim() }, "Mover");
  }

  if (cfg.kind === "informix") {
    if (cfg.informixMode === "drda" && !cfg.database.trim()) {
      error("database", "Por DRDA hay que indicar la base de datos: el driver IBM CLI no conecta sin ella.");
    }
    if (show.instance && !cfg.instance.trim()) {
      if (cfg.informixMode === "sqli") error("instance", "El Client SDK necesita INFORMIXSERVER: el nombre del servidor (DBSERVERNAME) o uno de sus alias.");
      else if (cfg.informixMode === "auto") warn("instance", "Sin INFORMIXSERVER conecta por JDBC; el Client SDK lo necesita.");
    }
  }

  if (show.file && !cfg.filePath.trim()) error("filePath", "Elige el fichero de la base de datos, o «Memoria».");

  if (show.odbc) {
    const text = cfg.odbcConnStr.trim();
    if (!text) error("odbcConnStr", "Escribe la cadena de conexión: DSN=… o DRIVER={…};…");
    else if (!/(^|;)\s*(DSN|FILEDSN|DRIVER)\s*=/i.test(text)) error("odbcConnStr", "La cadena ODBC tiene que llevar DSN=, FILEDSN= o DRIVER=.");
  }
  // A password in the text would be kept in clear: on save it goes to the credential store (src-tauri model.rs).
  for (const field of ["odbcConnStr", "extra"] as const) {
    const found = inlinePassword(cfg[field]);
    if (found === null || (field === "extra" ? !show.extra : !show.odbc)) continue;
    warn(field, "Lleva la contraseña (PWD=): al guardar se pasa a «Contraseña» y se guarda en el almacén de credenciales de Windows.", { [field]: withoutInlinePassword(cfg[field]), password: found }, "Mover a «Contraseña»");
  }

  const ssh = cfg.ssh;
  if (show.ssh && ssh?.enabled) {
    if (!ssh.host.trim()) error("sshHost", "Indica el servidor SSH (el bastión).");
    else if (/\s/.test(ssh.host.trim())) error("sshHost", "El servidor SSH no puede llevar espacios.");
    if (ssh.port !== null && ssh.port !== undefined && (!Number.isInteger(ssh.port) || ssh.port < 1 || ssh.port > 65535)) error("sshPort", "El puerto SSH es un número entre 1 y 65535 (normalmente 22).");
    if (!ssh.user.trim()) error("sshUser", "Indica el usuario SSH.");
    if (ssh.auth === "key" && !ssh.keyPath.trim() && !ssh.privateKey?.trim() && !sshKeySaved) error("sshKey", "Elige el fichero de la clave privada o pégala.");
    const wrong = ssh.jumps.map((jump) => jump.trim()).filter((jump) => jump && !parseJump(jump));
    if (wrong.length) error("sshJumps", `No se entiende ${wrong.map((jump) => `«${jump}»`).join(", ")}: cada salto va en una línea como usuario@servidor:puerto.`);
    // SQL Server Browser (UDP 1434) does not cross the tunnel: a named instance needs its port.
    if (cfg.kind === "mssql" && (cfg.instance.trim() || /\\/.test(cfg.host)) && (cfg.port === null || cfg.port === undefined)) {
      error("port", "Por un túnel SSH la instancia con nombre necesita su puerto: SQL Server Browser no cruza el túnel.");
    }
  }

  if (show.extra && cfg.extra.trim()) {
    for (const part of cfg.extra.split(/[;\n\r]/).map((p) => p.trim()).filter(Boolean)) {
      const at = part.indexOf("=");
      if (at < 0) {
        error("extra", `«${part}» no tiene la forma clave=valor (separa los parámetros con «;»).`);
        break;
      }
      const key = part.slice(0, at).trim();
      if (!key || /\s/.test(key)) {
        error("extra", `«${part}»: la clave no puede estar vacía ni llevar espacios.`);
        break;
      }
    }
  }
  return out;
}

/** Whether some issue is an error (they block saving and testing). */
export const hasErrors = (issues: FieldIssue[]) => issues.some((issue) => issue.level === "error");

const ENCRYPTION_LABEL: Record<string, string> = { required: "cifrado obligatorio", login: "cifrado preferido", off: "sin cifrado" };

/**
 * Fills a connection from a JDBC URL: the engine (keeping name, folder, colour and flags when it changes) and every
 * field the URL gives. The URL describes the whole connection, so database, instance and extra parameters it does
 * not mention are cleared; the user stays when the URL has none. Never the password. `notes`: a summary of what was
 * filled, then what was left out. null when it is not a JDBC URL of an engine Celer connects to.
 */
export function applyJdbcUrl(cfg: ConnConfig, url: string): { cfg: ConnConfig; notes: string[] } | null {
  const info = parseJdbc(url);
  if (!info) return null;
  const same = cfg.kind === info.kind;
  const base = emptyConn(info.kind);
  const next: ConnConfig = same
    ? { ...cfg }
    : {
        ...base,
        id: cfg.id,
        name: cfg.name,
        folder: cfg.folder,
        color: cfg.color,
        production: cfg.production,
        environment: cfg.environment,
        envLabel: cfg.envLabel,
        envColor: cfg.envColor,
        readOnly: cfg.readOnly,
        savePassword: cfg.savePassword,
        startupSql: cfg.startupSql,
        password: cfg.password,
        ssh: cfg.ssh,
      };
  const filled: string[] = [];
  if (info.kind === "sqlite") {
    next.filePath = info.file ?? ":memory:";
    next.host = "";
    filled.push(next.filePath === ":memory:" ? "base en memoria" : `fichero ${next.filePath}`);
  } else {
    if (info.kind === "informix") next.informixMode = informixModeFor(info, same ? cfg.informixMode : base.informixMode);
    next.host = info.host ?? "localhost";
    next.instance = info.instance ?? "";
    next.port = info.port ?? defaultPort(next);
    next.database = info.database ?? "";
    if (info.user) next.user = info.user;
    if (info.kind === "mssql") {
      next.authMethod = info.authMethod ?? "";
      next.integratedAuth = !info.authMethod && (info.integratedAuth ?? false);
    }
    if (info.encryption) next.encryption = info.encryption;
    if (info.trustCert !== undefined) next.trustCert = info.trustCert;
    next.extra = info.params ?? "";
    filled.push(`servidor ${next.host}`);
    if (next.instance) filled.push(`${info.kind === "informix" ? "INFORMIXSERVER" : "instancia"} ${next.instance}`);
    filled.push(`puerto ${next.port ?? "predeterminado"}`);
    if (next.database) filled.push(`base ${next.database}`);
    if (next.authMethod?.startsWith("entra")) filled.push(ENTRA_METHODS.find((m) => m.value === next.authMethod)?.label ?? "Microsoft Entra ID");
    else if (next.integratedAuth) filled.push("autenticación de Windows");
    else if (info.user) filled.push(`usuario ${info.user}`);
    if (info.kind === "informix") filled.push(next.informixMode === "drda" ? "protocolo DRDA" : "protocolo SQLI");
    if (info.encryption) filled.push(ENCRYPTION_LABEL[info.encryption] ?? info.encryption);
    if (info.trustCert === true && next.encryption !== "off") filled.push("confiar en el certificado");
    if (info.params) filled.push(`parámetros extra ${info.params}`);
  }
  const notes = [`${engineOf(info.kind).label}: ${filled.join(", ")}.`];
  if (info.password) notes.push("La URL traía una contraseña: no se ha copiado. Escríbela en «Contraseña».");
  if (info.otherHosts.length) notes.push(`Celer conecta al primer servidor; no se usan: ${info.otherHosts.join(", ")}.`);
  if (info.ignored.length) notes.push(`Parámetros de la URL que Celer no usa: ${info.ignored.join(", ")}.`);
  return { cfg: next, notes };
}

/** SQLI URLs keep a SQLI protocol the connection already had (Automático, JDBC or Client SDK). */
function informixModeFor(info: JdbcInfo, current: string): string {
  if (info.informixMode === "drda") return "drda";
  return current === "jdbc" || current === "sqli" || current === "auto" ? current : "auto";
}

/**
 * The usual port of a connection (Informix: 9089 for DRDA, 9088 for SQLI). None for a SQL Server named instance:
 * SQL Server Browser tells its port, as mssql-jdbc does.
 */
export function defaultPort(cfg: ConnConfig): number | null {
  if (cfg.kind === "informix") return cfg.informixMode === "drda" ? 9089 : 9088;
  if (cfg.kind === "mssql" && cfg.instance.trim()) return null;
  return engineOf(cfg.kind).port;
}

/**
 * The patch that sets a SQL Server instance (plus `patch`): the port, if it is still the default 1433, is left empty
 * so that SQL Server Browser gives the instance's own port. A port the user typed stays.
 */
export function withInstanceName(cfg: ConnConfig, instance: string, patch: Partial<ConnConfig> = {}): Partial<ConnConfig> {
  const out: Partial<ConnConfig> = { ...patch, instance };
  if (cfg.kind === "mssql" && instance.trim() && cfg.port === engineOf("mssql").port) out.port = null;
  return out;
}

/** Whether a text looks like a JDBC URL (pasted in the server field, for example). */
export const looksLikeJdbcUrl = (text: string) => /^\s*jdbc:[a-z]/i.test(text);
