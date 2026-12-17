import { BookOpen, CircleAlert, CircleCheck, Copy, FolderOpen, Lightbulb, LoaderCircle, Minus, OctagonX, X } from "lucide-solid";
import { createMemo, createSignal, For, Show } from "solid-js";
import { EngineIcon } from "../icons";
import { api } from "../api";
import { browseSqlite, connect, copyText, formatMs, plainError, setState, state, submitConnection, testConnection } from "../state";
import { knownFolders } from "../connManage";
import { ENGINES, emptyConn, emptySsh, engineOf, type ConnConfig, type ConnSummary, type ConnTestReport, type DbKind, type SshConfig } from "../types";
import { isMongoUri, mongoUriSummary } from "../mongo";
import { ENTRA_METHODS, applyJdbcUrl, defaultPort, hasErrors, looksLikeJdbcUrl, validateConn, visibleFields, withInstanceName, type FieldIssue, type IssueField } from "../connForm";
import { Dialog } from "./Modals";
import { EnvChip } from "./ConsoleSafety";
import { ENV_SWATCHES, ENVIRONMENTS, envIdOf, envPatch, envSuggestions, type EnvId } from "../environment";
import { openInformixGuide } from "./InformixDrivers";

/** Informix: what each protocol needs, under the protocol select. */
const INFORMIX_MODES: Record<string, string> = {
  auto: "El Client SDK si está instalado; si no, JDBC (Celer ofrece descargar lo que falte).",
  jdbc: "SQLI, el protocolo nativo (puerto 9088), con Java y el driver JDBC de IBM, como DBeaver.",
  sqli: "SQLI con el driver ODBC del Informix Client SDK, que tiene que estar instalado.",
  drda: "DRDA (a menudo el puerto 9089) con el driver IBM CLI: el servidor necesita un listener drsoctcp.",
};

/**
 * Folder of a connection: every folder (nested ones as "Clientes/Egarsat", and the empty ones created in the explorer),
 * "Sin carpeta", or "Nueva carpeta…" to type one.
 * (A <datalist> only suggests entries matching what is already typed, so other folders never showed.)
 */
function FolderPicker(props: { value: string; onChange: (folder: string) => void }) {
  const NEW = "__celer_new_folder__";
  const [typing, setTyping] = createSignal(Boolean(props.value) && !knownFolders().includes(props.value));
  return (
    <Show
      when={!typing()}
      fallback={
        <div class="folder-new">
          <input value={props.value} placeholder="Nombre de la carpeta" ref={(el) => queueMicrotask(() => el.focus())} onInput={(event) => props.onChange(event.currentTarget.value)} />
          <button type="button" class="icon-btn tiny" title="Elegir una carpeta existente" onClick={() => { setTyping(false); if (!knownFolders().includes(props.value)) props.onChange(""); }}>
            <X size={12} />
          </button>
        </div>
      }
    >
      <select
        onChange={(event) => {
          const value = event.currentTarget.value;
          if (value === NEW) {
            setTyping(true);
            props.onChange("");
          } else props.onChange(value);
        }}
      >
        <option value="" selected={!props.value}>Sin carpeta</option>
        <For each={knownFolders()}>{(folder) => <option value={folder} selected={folder === props.value}>{folder}</option>}</For>
        <option value={NEW}>Nueva carpeta…</option>
      </select>
    </Show>
  );
}

/** The messages of one field, under it; a warning may offer its fix ("Separar"). */
function FieldMessages(props: { issues: FieldIssue[]; onFix: (patch: Partial<ConnConfig>) => void }) {
  return (
    <For each={props.issues}>
      {(issue) => (
        <small class="field-msg" classList={{ error: issue.level === "error", warning: issue.level === "warning" }} role={issue.level === "error" ? "alert" : undefined}>
          {issue.message}
          <Show when={issue.fix}>
            {(fix) => (
              <>
                {" "}
                <button type="button" class="text-link" onClick={() => props.onFix(fix())}>{issue.fixLabel ?? "Corregir"}</button>
              </>
            )}
          </Show>
        </small>
      )}
    </For>
  );
}

/** "Probar conexión": each step with its time, how Celer got there and, when it failed, what to do. */
function TestReportView(props: { report: ConnTestReport }) {
  const stepIcon = (status: string) => (status === "ok" ? <CircleCheck size={14} /> : status === "failed" ? <OctagonX size={14} /> : <Minus size={14} />);
  return (
    <div class="test-report">
      <div class="test-head">
        {props.report.ok ? <CircleCheck size={15} /> : <CircleAlert size={15} />}
        <b>{props.report.ok ? "Conexión correcta" : "No se pudo conectar"}</b>
        <Show when={props.report.totalMs > 0}><span class="test-total">{formatMs(props.report.totalMs)}</span></Show>
      </div>
      <Show when={props.report.steps.length}>
        <ol class="test-steps">
          <For each={props.report.steps}>
            {(step) => (
              <li classList={{ [step.status]: true }}>
                <span class="step-icon" aria-label={step.status === "ok" ? "correcto" : step.status === "failed" ? "falló" : "no aplica"}>{stepIcon(step.status)}</span>
                <span class="step-label">{step.label}</span>
                <span class="step-detail" title={step.detail}>{step.detail}</span>
                <span class="step-ms">{step.status === "skipped" ? "—" : formatMs(step.ms)}</span>
              </li>
            )}
          </For>
        </ol>
      </Show>
      <Show when={props.report.serverInfo}>
        <div class="test-line"><span>Servidor</span><span>{props.report.serverInfo}</span></div>
      </Show>
      <Show when={props.report.route}>
        <div class="test-line"><span>Vía</span><span>{props.report.route}</span></div>
      </Show>
      <Show when={!props.report.ok && props.report.hint}>
        <div class="test-hint"><Lightbulb size={14} /><p>{props.report.hint}</p></div>
      </Show>
      <Show when={!props.report.ok && props.report.error}>
        <details class="test-error" open={!props.report.hint}>
          <summary>Error del driver</summary>
          <pre>{plainError(props.report.error)}</pre>
          <button type="button" class="btn tiny" onClick={() => void copyText(plainError(props.report.error), "Error copiado")}><Copy size={13} /> Copiar</button>
        </details>
      </Show>
    </div>
  );
}

const SSH_AUTH: Record<string, string> = {
  password: "La contraseña del usuario SSH; se guarda en el almacén de credenciales del sistema.",
  key: "Una clave privada OpenSSH, PEM o PuTTY (.ppk): su fichero, o pegada aquí (se guarda en el almacén de credenciales).",
  agent: "Las claves cargadas en el agente: Pageant o el agente de OpenSSH en Windows, ssh-agent en Linux y macOS.",
};

/**
 * «Túnel SSH»: the bastion, how to log in to it and the jump hosts on the way. The database's server and port above
 * are the ones the SSH server reaches. Secrets typed here go to the credential store; empty means «sin cambios».
 */
function SshSection(props: {
  ssh: SshConfig;
  saved: { password: boolean; passphrase: boolean; key: boolean } | undefined;
  issuesOf: (field: IssueField) => FieldIssue[];
  invalid: (field: IssueField) => boolean;
  touch: (field: IssueField) => void;
  onChange: (patch: Partial<SshConfig>) => void;
  onFix: (patch: Partial<ConnConfig>) => void;
}) {
  const ssh = () => props.ssh;
  const [pasting, setPasting] = createSignal(Boolean(props.ssh.privateKey) || (props.ssh.auth === "key" && !props.ssh.keyPath && Boolean(props.saved?.key)));
  const savedHint = (has: boolean | undefined) => (has ? "guardada (escribe otra para cambiarla)" : "");
  return (
    <div class="ssh-section">
      <label class="check"><input type="checkbox" checked={ssh().enabled} onChange={(event) => props.onChange({ enabled: event.currentTarget.checked })} /> Conectar por un túnel SSH</label>
      <Show when={ssh().enabled}>
        <small class="field-hint">El servidor y el puerto de la base, arriba, son los que ve el servidor SSH («localhost» es el propio servidor SSH).</small>
        <div class="form-row">
          <label class="field grow">
            <span>Servidor SSH</span>
            <input value={ssh().host} placeholder="bastion.empresa.com" spellcheck={false} aria-invalid={props.invalid("sshHost")} onInput={(event) => props.onChange({ host: event.currentTarget.value })} onBlur={() => props.touch("sshHost")} />
            <FieldMessages issues={props.issuesOf("sshHost")} onFix={props.onFix} />
          </label>
          <label class="field" style={{ width: "96px" }}>
            <span>Puerto</span>
            <input type="number" value={ssh().port ?? ""} placeholder="22" aria-invalid={props.invalid("sshPort")} onInput={(event) => props.onChange({ port: event.currentTarget.value ? Number(event.currentTarget.value) : null })} onBlur={() => props.touch("sshPort")} />
            <FieldMessages issues={props.issuesOf("sshPort")} onFix={props.onFix} />
          </label>
        </div>
        <div class="form-row">
          <label class="field grow">
            <span>Usuario SSH</span>
            <input value={ssh().user} spellcheck={false} aria-invalid={props.invalid("sshUser")} onInput={(event) => props.onChange({ user: event.currentTarget.value })} onBlur={() => props.touch("sshUser")} />
            <FieldMessages issues={props.issuesOf("sshUser")} onFix={props.onFix} />
          </label>
          <label class="field grow">
            <span>Autenticación</span>
            <select value={ssh().auth} onChange={(event) => props.onChange({ auth: event.currentTarget.value })}>
              <option value="password">Contraseña</option>
              <option value="key">Clave privada</option>
              <option value="agent">Agente SSH (Pageant, ssh-agent)</option>
            </select>
          </label>
        </div>
        <small class="field-hint">{SSH_AUTH[ssh().auth] ?? ""}</small>
        <Show when={ssh().auth === "password"}>
          <label class="field">
            <span>Contraseña SSH</span>
            <input type="password" value={ssh().password ?? ""} placeholder={savedHint(props.saved?.password)} onInput={(event) => props.onChange({ password: event.currentTarget.value })} />
          </label>
        </Show>
        <Show when={ssh().auth === "key"}>
          <Show
            when={!pasting()}
            fallback={
              <label class="field">
                <span>Clave privada <button type="button" class="text-link" onClick={() => { setPasting(false); props.onChange({ privateKey: "" }); }}>usar un fichero</button></span>
                <textarea rows="4" spellcheck={false} class="ssh-key" value={ssh().privateKey ?? ""} aria-invalid={props.invalid("sshKey")} placeholder={props.saved?.key ? "guardada (pega otra para cambiarla)" : "-----BEGIN OPENSSH PRIVATE KEY-----…"} onInput={(event) => props.onChange({ privateKey: event.currentTarget.value, keyPath: "" })} onBlur={() => props.touch("sshKey")} />
                <FieldMessages issues={props.issuesOf("sshKey")} onFix={props.onFix} />
              </label>
            }
          >
            <label class="field">
              <span>Fichero de la clave <button type="button" class="text-link" onClick={() => { setPasting(true); props.onChange({ keyPath: "" }); }}>pegar la clave</button></span>
              <div class="input-group">
                <input value={ssh().keyPath} placeholder="~/.ssh/id_ed25519  ·  C:\Users\…\clave.ppk" spellcheck={false} aria-invalid={props.invalid("sshKey")} onInput={(event) => props.onChange({ keyPath: event.currentTarget.value })} onBlur={() => props.touch("sshKey")} />
                <button type="button" class="btn" onClick={() => void browseKey((path) => props.onChange({ keyPath: path }))}><FolderOpen size={14} /> Examinar</button>
              </div>
              <FieldMessages issues={props.issuesOf("sshKey")} onFix={props.onFix} />
            </label>
          </Show>
          <label class="field">
            <span>Frase de paso <small class="muted">(si la clave la tiene)</small></span>
            <input type="password" value={ssh().passphrase ?? ""} placeholder={savedHint(props.saved?.passphrase)} onInput={(event) => props.onChange({ passphrase: event.currentTarget.value })} />
          </label>
        </Show>
        <label class="field">
          <span>Saltos previos <small class="muted">(opcional: uno por línea, en orden, usuario@servidor:puerto; con la misma autenticación)</small></span>
          <textarea
            rows="2"
            spellcheck={false}
            value={ssh().jumps.join("\n")}
            aria-invalid={props.invalid("sshJumps")}
            placeholder="ops@salto.empresa.com:22"
            onInput={(event) => props.onChange({ jumps: event.currentTarget.value.split("\n") })}
            onBlur={() => {
              props.onChange({ jumps: ssh().jumps.map((jump) => jump.trim()).filter(Boolean) });
              props.touch("sshJumps");
            }}
          />
          <FieldMessages issues={props.issuesOf("sshJumps")} onFix={props.onFix} />
        </label>
      </Show>
    </div>
  );
}

/** Picks a private key file (any name: id_ed25519, clave.ppk…). */
async function browseKey(onPick: (path: string) => void) {
  const path = await api().pickOpenPath([{ name: "Clave privada", extensions: ["*"] }]);
  if (path) onPick(path);
}

export function ConnectionDialog(props: { cfg: ConnConfig }) {
  const [cfg, setCfg] = createSignal<ConnConfig>({ ...props.cfg });
  const [advanced, setAdvanced] = createSignal(false);
  const [sshOpen, setSshOpen] = createSignal(Boolean(props.cfg.ssh?.enabled));
  const sshSaved = () => (props.cfg as ConnSummary).sshSaved;
  const setSsh = (patch: Partial<SshConfig>) => setCfg({ ...cfg(), ssh: { ...(cfg().ssh ?? emptySsh()), ...patch } });
  const [url, setUrl] = createSignal("");
  const [urlNotes, setUrlNotes] = createSignal<string[]>([]);
  const [urlError, setUrlError] = createSignal("");
  // Messages show for the fields already left, and for every field after trying to save or test.
  const [touched, setTouched] = createSignal<Set<IssueField>>(new Set());
  const [tried, setTried] = createSignal(false);
  let form: HTMLFormElement | undefined;
  const set = <K extends keyof ConnConfig>(key: K, value: ConnConfig[K]) => setCfg({ ...cfg(), [key]: value });
  const kind = () => cfg().kind;
  const show = createMemo(() => visibleFields(cfg()));
  const editing = () => Boolean(props.cfg.id);
  const issues = createMemo(() => validateConn(cfg(), state.connections, Boolean(sshSaved()?.key)));
  const issuesOf = (field: IssueField) => (tried() || touched().has(field) ? issues().filter((issue) => issue.field === field) : []);
  const invalid = (field: IssueField) => issuesOf(field).some((issue) => issue.level === "error");
  // Opened by hand, or by an error in it after trying to save or test (its first wrong field takes the focus).
  const sshShown = () => sshOpen() || (tried() && issues().some((issue) => issue.level === "error" && issue.field.startsWith("ssh")));
  const touch = (field: IssueField) => {
    if (!touched().has(field)) setTouched(new Set([...touched(), field]));
  };
  const fix = (patch: Partial<ConnConfig>) => setCfg({ ...cfg(), ...patch });

  /** The sign-in method: Microsoft Entra ID replaces Windows authentication, which is a checkbox of its own. */
  const pickAuth = (method: string) => fix({ authMethod: method, integratedAuth: method ? false : cfg().integratedAuth });

  function pickEngine(next: DbKind) {
    const base = emptyConn(next);
    const current = cfg();
    setCfg({
      ...base,
      id: current.id,
      name: current.name,
      folder: current.folder,
      color: current.color,
      production: current.production,
      environment: current.environment,
      envLabel: current.envLabel,
      envColor: current.envColor,
      readOnly: current.readOnly,
      // Kept (hidden for SQLite and ODBC, which do not use it).
      ssh: current.ssh,
      host: next === "sqlite" || next === "odbc" ? "" : current.host || "localhost",
      // SQLite and generic ODBC have no database field: a value carried over could not be seen or cleared.
      database: next === "sqlite" || next === "odbc" ? "" : current.database,
    });
    setState({ testOutput: "", testOk: null, testReport: null });
  }

  /** The usual port goes with the protocol (SQLI 9088, DRDA 9089) unless the user typed another one. */
  function pickInformixMode(mode: string) {
    const port = cfg().port;
    const next = mode === "drda" ? 9089 : 9088;
    setCfg({ ...cfg(), informixMode: mode, port: port === 9088 || port === 9089 || port === null ? next : port });
  }

  /** Fills the form from a JDBC URL: engine, server, port, instance, database, user, encryption, extra parameters. */
  function applyUrl(text: string) {
    setUrl(text.trim());
    if (!text.trim()) {
      setUrlNotes([]);
      setUrlError("");
      return;
    }
    if (!looksLikeJdbcUrl(text)) {
      setUrlNotes([]);
      setUrlError("Una URL JDBC empieza por «jdbc:», por ejemplo jdbc:postgresql://servidor:5432/base.");
      return;
    }
    const applied = applyJdbcUrl(cfg(), text);
    if (!applied) {
      setUrlNotes([]);
      setUrlError("Celer no reconoce esta URL. Admite jdbc:sqlserver, jdbc:jtds:sqlserver, jdbc:informix-sqli, jdbc:ids, jdbc:postgresql, jdbc:mysql, jdbc:mariadb y jdbc:sqlite.");
      return;
    }
    setUrlError("");
    setUrlNotes(applied.notes);
    // Advanced settings the URL filled are opened, so nothing changes out of sight.
    if (applied.cfg.extra || applied.cfg.encryption !== cfg().encryption) setAdvanced(true);
    setCfg(applied.cfg);
    setState({ testOutput: "", testOk: null, testReport: null });
  }

  function autoName(c: ConnConfig) {
    if (c.name.trim()) return c.name.trim();
    if (c.kind === "sqlite") return c.filePath ? c.filePath.split(/[\\/]/).pop() || "SQLite" : "SQLite";
    if (c.kind === "mongo" && isMongoUri(c.odbcConnStr)) {
      const uri = mongoUriSummary(c.odbcConnStr);
      return `${c.database || uri.database ? `${c.database || uri.database}@` : ""}${uri.host || "MongoDB"}`;
    }
    return `${c.database ? `${c.database}@` : ""}${c.host || engineOf(c.kind).label}`;
  }

  /** Errors block saving and testing: they show at once, and the first wrong field gets the focus. */
  function blocked() {
    if (!hasErrors(issues())) return false;
    setTried(true);
    queueMicrotask(() => form?.querySelector<HTMLElement>("[aria-invalid='true']")?.focus());
    return true;
  }

  async function save(andConnect: boolean) {
    if (blocked()) return;
    const c = { ...cfg(), name: autoName(cfg()) };
    try {
      const saved = await submitConnection(c);
      if (andConnect) void connect(saved.id, c.password || undefined);
    } catch (err) {
      setState({ testOutput: String(err), testOk: false, testReport: null });
    }
  }

  function test() {
    if (blocked()) return;
    void testConnection({ ...cfg(), name: autoName(cfg()) });
  }

  return (
    <Dialog title={editing() ? `Propiedades de ${props.cfg.name}` : "Nueva conexión"} wide class="conn-dialog" onClose={() => setState("connDialog", null)}>
      <div class="conn-layout">
        <nav class="engine-list">
          <For each={ENGINES}>
            {(engine) => (
              <button type="button" classList={{ on: kind() === engine.kind }} onClick={() => pickEngine(engine.kind)}>
                <EngineIcon kind={engine.kind} size={20} />
                <span>
                  <b>{engine.label}</b>
                  <small>{engine.hint}</small>
                </span>
              </button>
            )}
          </For>
        </nav>
        <form
          class="conn-form"
          ref={form}
          onSubmit={(event) => {
            event.preventDefault();
            void save(!editing());
          }}
        >
          {/* MongoDB has its own «URI de conexión» below: no JDBC URL. */}
          <Show when={kind() !== "mongo"}>
          <label class="field">
            <span>URL JDBC <small class="muted">(opcional: pégala y Celer rellena el formulario)</small></span>
            <input
              value={url()}
              spellcheck={false}
              placeholder="jdbc:sqlserver://servidor:1433;databaseName=…  ·  jdbc:postgresql://…  ·  jdbc:informix-sqli://…"
              aria-invalid={Boolean(urlError())}
              onInput={(event) => {
                // Typing it halfway does not complain yet: it applies on paste, Enter or leaving the field.
                const value = event.currentTarget.value;
                setUrl(value);
                if (!value.trim()) applyUrl("");
              }}
              onPaste={(event) => {
                const text = event.clipboardData?.getData("text") ?? "";
                if (!text.trim()) return;
                event.preventDefault();
                applyUrl(text);
              }}
              onChange={(event) => applyUrl(event.currentTarget.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  applyUrl(event.currentTarget.value);
                }
              }}
            />
            <Show when={urlError()}><small class="field-msg error" role="alert">{urlError()}</small></Show>
            <Show when={urlNotes().length}>
              <div class="url-notes" role="status">
                <For each={urlNotes()}>{(note, index) => <small classList={{ "field-hint": index() === 0, "field-msg": index() > 0, warning: index() > 0 }}>{note}</small>}</For>
              </div>
            </Show>
          </label>
          </Show>

          <div class="form-row">
            <label class="field grow">
              <span>Nombre</span>
              <input value={cfg().name} placeholder={autoName({ ...cfg(), name: "" })} onInput={(event) => set("name", event.currentTarget.value)} onBlur={() => touch("name")} ref={(el) => queueMicrotask(() => el.focus())} />
              <FieldMessages issues={issuesOf("name")} onFix={fix} />
            </label>
            <label class="field" style={{ width: "170px" }}>
              <span>Carpeta</span>
              <FolderPicker value={cfg().folder} onChange={(folder) => set("folder", folder)} />
            </label>
          </div>

          <Show when={show().file}>
            <label class="field">
              <span>Fichero</span>
              <div class="input-group">
                <input value={cfg().filePath} placeholder="C:\datos\app.db  ·  :memory:" aria-invalid={invalid("filePath")} onInput={(event) => set("filePath", event.currentTarget.value)} onBlur={() => touch("filePath")} />
                <button type="button" class="btn" onClick={() => void browseSqlite((path) => set("filePath", path))}><FolderOpen size={14} /> Examinar</button>
                <button type="button" class="btn" onClick={() => set("filePath", ":memory:")}>Memoria</button>
              </div>
              <FieldMessages issues={issuesOf("filePath")} onFix={fix} />
              <small class="field-hint">Si el fichero no existe se crea al conectar.</small>
            </label>
          </Show>

          <Show when={show().odbc}>
            <label class="field">
              <span>Cadena de conexión</span>
              <textarea rows="3" spellcheck={false} value={cfg().odbcConnStr} aria-invalid={invalid("odbcConnStr")} placeholder="DSN=mi_origen;UID=usuario  o  DRIVER={…};SERVER=…  (la contraseña, abajo)" onInput={(event) => set("odbcConnStr", event.currentTarget.value)} onBlur={() => touch("odbcConnStr")} />
              <FieldMessages issues={issuesOf("odbcConnStr")} onFix={fix} />
            </label>
          </Show>

          <Show when={show().mongoUri}>
            <label class="field">
              <span>URI de conexión <small class="muted">(opcional: si no, servidor y puerto)</small></span>
              <textarea rows="2" spellcheck={false} value={cfg().odbcConnStr} aria-invalid={invalid("odbcConnStr")} placeholder="mongodb://usuario@servidor:27017/base?replicaSet=rs0  ·  mongodb+srv://cluster0.ejemplo.net" onInput={(event) => set("odbcConnStr", event.currentTarget.value)} onBlur={() => touch("odbcConnStr")} />
              <FieldMessages issues={issuesOf("odbcConnStr")} onFix={fix} />
              <small class="field-hint">La URI manda sobre servidor, puerto, TLS y opciones. La contraseña, mejor abajo: se guarda en el almacén de credenciales.</small>
            </label>
          </Show>

          <Show when={show().host}>
            <div class="form-row">
              <label class="field grow">
                <span>Servidor</span>
                <input
                  value={cfg().host}
                  placeholder="localhost"
                  spellcheck={false}
                  aria-invalid={invalid("host")}
                  onInput={(event) => set("host", event.currentTarget.value)}
                  onBlur={() => touch("host")}
                  onPaste={(event) => {
                    // A JDBC URL pasted here fills the whole form, as in "URL JDBC".
                    const text = event.clipboardData?.getData("text") ?? "";
                    if (looksLikeJdbcUrl(text)) {
                      event.preventDefault();
                      applyUrl(text);
                    }
                  }}
                />
                <FieldMessages issues={issuesOf("host")} onFix={fix} />
              </label>
              <label class="field" style={{ width: "96px" }}>
                <span>Puerto</span>
                <input
                  type="number"
                  value={cfg().port ?? ""}
                  placeholder={String(defaultPort(cfg()) ?? "")}
                  aria-invalid={invalid("port")}
                  onInput={(event) => set("port", event.currentTarget.value ? Number(event.currentTarget.value) : null)}
                  onBlur={() => touch("port")}
                />
                <FieldMessages issues={issuesOf("port")} onFix={fix} />
              </label>
            </div>
          </Show>

          <Show when={show().informixMode}>
            <label class="field">
              <span>Protocolo</span>
              <select value={cfg().informixMode} onChange={(event) => pickInformixMode(event.currentTarget.value)}>
                <option value="auto">Automático (recomendado)</option>
                <option value="jdbc">SQLI (JDBC)</option>
                <option value="sqli">SQLI (Client SDK / ODBC)</option>
                <option value="drda">DRDA (IBM CLI)</option>
              </select>
              <small class="field-hint">
                {INFORMIX_MODES[cfg().informixMode] ?? ""}{" "}
                <button type="button" class="text-link" onClick={() => openInformixGuide()}>¿Cuál elijo?</button>
              </small>
            </label>
          </Show>

          <Show when={show().entra}>
            <label class="field">
              <span>Inicio de sesión</span>
              <select value={cfg().authMethod ?? ""} onChange={(event) => pickAuth(event.currentTarget.value)}>
                <option value="">{kind() === "mssql" ? "Usuario y contraseña de SQL Server (o Windows)" : "Usuario y contraseña"}</option>
                <For each={ENTRA_METHODS}>{(method) => <option value={method.value}>{method.label}</option>}</For>
              </select>
              <Show when={show().entraHint}><small class="field-hint">{show().entraHint}</small></Show>
            </label>
          </Show>

          <Show when={show().entraTenant || show().entraClient}>
            <div class="form-row">
              <Show when={show().entraTenant}>
                <label class="field grow">
                  <span>Tenant <Show when={cfg().authMethod !== "entra-sp"}><small class="muted">(opcional)</small></Show></span>
                  <input value={cfg().entraTenant ?? ""} spellcheck={false} placeholder="id o dominio, p. ej. contoso.onmicrosoft.com" onInput={(event) => set("entraTenant", event.currentTarget.value)} />
                </label>
              </Show>
              <Show when={show().entraClient}>
                <label class="field grow">
                  <span>Id de aplicación (cliente) <Show when={cfg().authMethod !== "entra-sp"}><small class="muted">(opcional)</small></Show></span>
                  <input value={cfg().entraClientId ?? ""} spellcheck={false} placeholder={cfg().authMethod === "entra-sp" ? "obligatorio" : "por defecto, el cliente público de Azure CLI"} onInput={(event) => set("entraClientId", event.currentTarget.value)} />
                </label>
              </Show>
            </div>
          </Show>

          <Show when={show().user || show().password}>
            <div class="form-row">
              <Show when={show().user}>
                <label class="field grow">
                  <span>{show().userLabel}</span>
                  <input value={cfg().user} spellcheck={false} aria-invalid={invalid("user")} onInput={(event) => set("user", event.currentTarget.value)} onBlur={() => touch("user")} />
                  <FieldMessages issues={issuesOf("user")} onFix={fix} />
                </label>
              </Show>
              <Show when={show().password}>
                <label class="field grow">
                  <span>{show().passwordLabel}</span>
                  <input type="password" value={cfg().password ?? ""} placeholder={editing() ? "sin cambios" : ""} onInput={(event) => set("password", event.currentTarget.value)} />
                </label>
              </Show>
            </div>
          </Show>

          <Show when={show().database || show().instance}>
            <div class="form-row">
              <Show when={show().database}>
                <label class="field grow">
                  <span>Base de datos</span>
                  <input
                    value={cfg().database}
                    spellcheck={false}
                    aria-invalid={invalid("database")}
                    placeholder={kind() === "postgres" ? "postgres" : kind() === "informix" && cfg().informixMode === "drda" ? "obligatoria por DRDA" : "opcional"}
                    onInput={(event) => set("database", event.currentTarget.value)}
                    onBlur={() => touch("database")}
                  />
                  <FieldMessages issues={issuesOf("database")} onFix={fix} />
                </label>
              </Show>
              <Show when={show().instance}>
                <label class="field grow">
                  <span>{show().instanceLabel}</span>
                  <input
                    value={cfg().instance}
                    spellcheck={false}
                    aria-invalid={invalid("instance")}
                    placeholder={kind() === "informix" ? "DBSERVERNAME o un alias" : "opcional (SQLEXPRESS…)"}
                    onInput={(event) => fix(withInstanceName(cfg(), event.currentTarget.value))}
                    onBlur={() => touch("instance")}
                  />
                  <FieldMessages issues={issuesOf("instance")} onFix={fix} />
                </label>
              </Show>
            </div>
          </Show>

          <Show when={show().savePassword || show().integratedAuth}>
            <div class="checks">
              <Show when={show().savePassword}>
                <label class="check"><input type="checkbox" checked={cfg().savePassword} onChange={(event) => set("savePassword", event.currentTarget.checked)} /> Recordar contraseña</label>
              </Show>
              <Show when={show().integratedAuth}>
                <label class="check"><input type="checkbox" checked={cfg().integratedAuth} onChange={(event) => set("integratedAuth", event.currentTarget.checked)} /> Autenticación de Windows</label>
              </Show>
            </div>
          </Show>

          {/* One Entorno row (#111): the environment (production included), read-only and the connection's colour, apart
              from the main block (engine, server, login, database). */}
          <div class="env-group" role="group" aria-label="Entorno">
            <EnvironmentField cfg={cfg()} onChange={fix} />
            <div class="env-extras">
              <label class="check"><input type="checkbox" checked={cfg().readOnly} onChange={(event) => set("readOnly", event.currentTarget.checked)} /> Solo lectura</label>
              <div class="env-color">
                <span>Color</span>
                <div class="swatches">
                  <button type="button" class="swatch none" classList={{ on: !cfg().color }} title="Automático" onClick={() => set("color", "")} />
                  <For each={["#E5534B", "#E8833A", "#D4A72C", "#57AB5A", "#4A9BD9", "#986EE2", "#8B949E"]}>
                    {(color) => <button type="button" class="swatch" classList={{ on: cfg().color.toLowerCase() === color.toLowerCase() }} style={{ background: color }} title={color} onClick={() => set("color", color)} />}
                  </For>
                </div>
              </div>
            </div>
          </div>

          <Show
            when={show().ssh}
            fallback={
              <Show when={show().sshNote}>
                <small class="field-hint ssh-note">Túnel SSH: {show().sshNote}</small>
              </Show>
            }
          >
            <button type="button" class="disclosure" aria-expanded={sshShown()} onClick={() => setSshOpen(!sshShown())}>
              {sshShown() ? "▾" : "▸"} Túnel SSH{cfg().ssh?.enabled ? ` · ${cfg().ssh?.user ? `${cfg().ssh?.user}@` : ""}${cfg().ssh?.host || "sin servidor"}` : ""}
            </button>
            <Show when={sshShown()}>
              <SshSection ssh={cfg().ssh ?? emptySsh()} saved={sshSaved()} issuesOf={issuesOf} invalid={invalid} touch={touch} onChange={setSsh} onFix={fix} />
            </Show>
          </Show>

          <button type="button" class="disclosure" aria-expanded={advanced()} onClick={() => setAdvanced(!advanced())}>{advanced() ? "▾" : "▸"} Opciones avanzadas</button>
          <Show when={advanced()}>
            <div class="advanced">
              <Show when={show().encryption}>
                <div class="form-row">
                  <label class="field grow">
                    <span>Cifrado SSL/TLS</span>
                    <select value={cfg().encryption} onChange={(event) => set("encryption", event.currentTarget.value)}>
                      <option value="required">Obligatorio</option>
                      <Show when={kind() !== "mongo"} fallback={<option value="disable">Desactivado</option>}>
                        <option value="login">Preferido</option>
                        <option value="off">Desactivado</option>
                      </Show>
                    </select>
                  </label>
                  <Show when={show().trustCert}>
                    <label class="check" style={{ "align-self": "end", "padding-bottom": "6px" }}><input type="checkbox" checked={cfg().trustCert} onChange={(event) => set("trustCert", event.currentTarget.checked)} /> Confiar en el certificado</label>
                  </Show>
                </div>
                <Show when={show().trustCert && cfg().ssh?.enabled && cfg().encryption !== "off" && !cfg().trustCert}>
                  <small class="field-hint">
                    Por el túnel SSH, el certificado se comprueba con el nombre del servidor de la base tal y como está arriba, no con 127.0.0.1
                    {cfg().kind === "mysql" ? " (en MySQL y MariaDB se valida su cadena, no su nombre)" : ""}.
                  </small>
                </Show>
              </Show>
              <Show when={show().extra}>
                <label class="field">
                  <span>Parámetros extra</span>
                  <input value={cfg().extra} spellcheck={false} aria-invalid={invalid("extra")} placeholder={kind() === "mongo" ? "replicaSet=rs0&authSource=admin" : "clave=valor;clave2=valor2"} onInput={(event) => set("extra", event.currentTarget.value)} onBlur={() => touch("extra")} />
                  <FieldMessages issues={issuesOf("extra")} onFix={fix} />
                </label>
              </Show>
              <label class="field">
                <span>Script al conectar <small class="muted">(se ejecuta en cada sesión nueva)</small></span>
                <textarea
                  class="startup-sql"
                  rows={3}
                  spellcheck={false}
                  value={cfg().startupSql ?? ""}
                  placeholder={kind() === "postgres" ? "SET search_path TO ventas, public;" : kind() === "mssql" ? "SET LOCK_TIMEOUT 5000;" : kind() === "mysql" ? "SET SESSION sql_mode = 'ANSI_QUOTES';" : kind() === "mongo" ? "db.runCommand({ ping: 1 })" : "PRAGMA foreign_keys = ON;"}
                  onInput={(event) => set("startupSql", event.currentTarget.value)}
                />
              </label>
              <Show when={kind() !== "sqlite"}>
                <label class="field">
                  <span>
                    Mantener viva la conexión <small class="muted">(si el servidor corta las sesiones paradas: Celer las comprueba un poco antes)</small>
                  </span>
                  <div class="form-row keepalive-row">
                    <span>El servidor las corta a los</span>
                    <input
                      type="number"
                      min="0"
                      max="1440"
                      step="1"
                      value={cfg().keepaliveMin ?? 0}
                      aria-label="Minutos sin actividad tras los que el servidor corta una sesión (0: no mantener viva)"
                      onInput={(event) => set("keepaliveMin", Math.max(0, Math.min(1440, Math.round(Number(event.currentTarget.value) || 0))))}
                    />
                    <span>min sin actividad (0: no)</span>
                  </div>
                </label>
              </Show>
            </div>
          </Show>

          <Show when={state.testing || state.testOutput || state.testReport}>
            <div class="test-result" classList={{ ok: !state.testing && state.testOk === true, bad: !state.testing && state.testOk === false }} aria-live="polite">
              <Show when={!state.testing} fallback={<><LoaderCircle size={15} class="spin" /> Probando conexión…</>}>
                <Show
                  when={state.testReport}
                  fallback={
                    <>
                      {state.testOk ? <CircleCheck size={15} /> : <CircleAlert size={15} />}
                      <pre>{state.testOutput}</pre>
                    </>
                  }
                >
                  {(report) => <TestReportView report={report()} />}
                </Show>
                <Show when={state.testGuide}>
                  <button type="button" class="btn tiny" onClick={() => openInformixGuide(state.testGuide)}><BookOpen size={13} /> Guía</button>
                </Show>
              </Show>
            </div>
          </Show>

          <footer>
            <button type="button" class="btn" disabled={state.testing} onClick={test}>Probar conexión</button>
            <Show when={tried() && hasErrors(issues())}><span class="field-msg error">Revisa los campos marcados</span></Show>
            <span class="spacer" />
            <button type="button" class="btn" onClick={() => setState("connDialog", null)}>Cancelar</button>
            <Show when={!editing()}><button type="button" class="btn" onClick={() => void save(false)}>Guardar</button></Show>
            <button type="submit" class="btn primary">{editing() ? "Guardar" : "Guardar y conectar"}</button>
          </footer>
        </form>
      </div>
    </Dialog>
  );
}

/**
 * The connection's environment (src/environment.ts): Desarrollo, Pruebas, Preproducción, Producción or the user's own
 * name and colour. It colours every console, tab and explorer node of the connection; production also confirms
 * dangerous statements and warns sooner about open transactions.
 */
function EnvironmentField(props: { cfg: ConnConfig; onChange: (patch: Partial<ConnConfig>) => void }) {
  const current = () => envIdOf(props.cfg);
  const pick = (id: EnvId) => props.onChange(envPatch(id, props.cfg));
  const choices: { id: EnvId; label: string; hint: string }[] = [{ id: "", label: "Sin indicar", hint: "Sin color de entorno" }, ...ENVIRONMENTS, { id: "custom", label: "Otro…", hint: "Un nombre y un color propios" }];
  return (
    <div class="field env-field">
      <span>Entorno</span>
      <div class="seg env-seg" role="radiogroup" aria-label="Entorno">
        <For each={choices}>
          {(choice) => (
            <button type="button" role="radio" aria-checked={current() === choice.id} classList={{ on: current() === choice.id, [`env-${choice.id || "none"}`]: true }} title={choice.hint} onClick={() => pick(choice.id)}>
              {choice.label}
            </button>
          )}
        </For>
      </div>
      <Show when={current() === "custom"}>
        <div class="form-row env-custom-row">
          <label class="field grow">
            <span>Nombre del entorno</span>
            <input value={props.cfg.envLabel ?? ""} maxLength={40} placeholder="QA, Formación, Cliente…" onInput={(event) => props.onChange({ envLabel: event.currentTarget.value })} />
          </label>
          <div class="field">
            <span>Color</span>
            <div class="swatches">
              <For each={ENV_SWATCHES}>
                {(color) => <button type="button" class="swatch" classList={{ on: (props.cfg.envColor ?? "").toLowerCase() === color.toLowerCase() }} style={{ background: color }} title={color} onClick={() => props.onChange({ envColor: color })} />}
              </For>
              <label class="swatch custom" title="Otro color">
                <input type="color" value={props.cfg.envColor || "#8b949e"} onChange={(event) => props.onChange({ envColor: event.currentTarget.value })} />
              </label>
            </div>
          </div>
        </div>
        <label class="check danger"><input type="checkbox" checked={props.cfg.production} onChange={(event) => props.onChange({ production: event.currentTarget.checked })} /> Tratar como producción <small>(confirma cambios peligrosos y avisa antes de transacciones largas)</small></label>
      </Show>
      <Show when={current()}>
        <div class="env-preview">
          <EnvChip conn={{ ...props.cfg, hasPassword: false }} />
          <For each={envSuggestions(props.cfg)}>{(text) => <small class="muted">{text}</small>}</For>
          <Show when={(props.cfg.production || current() === "staging") && !props.cfg.readOnly}>
            <button type="button" class="btn tiny" onClick={() => props.onChange({ readOnly: true })}>Marcar solo lectura</button>
          </Show>
        </div>
      </Show>
    </div>
  );
}
