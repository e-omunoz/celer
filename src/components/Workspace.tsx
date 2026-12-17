import { allSnippets } from "../snippets";
import { PlanView } from "./PlanView";
import { ResultCompare } from "./ResultCompare";
import { pickComparison } from "../resultCompare";
import {
  AlignLeft,
  ArrowDownToLine,
  ArrowRight,
  BookmarkPlus,
  Check,
  ChevronDown,
  CircleAlert,
  CircleCheck,
  Download,
  FileCode2,
  Filter,
  FolderOpen,
  Gauge,
  GitCompare,
  ListFilter,
  Lightbulb,
  Minus,
  PanelRight,
  Pin,
  Play,
  PlayCircle,
  Plus,
  RefreshCw,
  Rows3,
  Save,
  Sparkles,
  Square,
  Undo2,
  Upload,
  X,
} from "lucide-solid";
import { createEffect, createMemo, createSignal, For, Match, on, onCleanup, onMount, Show, Switch, untrack } from "solid-js";
import { EngineIcon, ObjIcon } from "../icons";
import { Gib } from "../gib/Gib";
import { isLate } from "../gib/reactions";
import { cellText, isNullCell, rowsLabel, whereHints } from "../sql";
import {
  gibShows,
  activeSql,
  canEdit,
  cancelActive,
  changeAutocommit,
  closeOtherTabs,
  closeTab,
  commitActive,
  connColor,
  connect,
  connectionById,
  copyText,
  deleteTableRows,
  displayRows,
  editCell,
  fetchAll,
  fetchMore,
  formatActive,
  formatMs,
  gib,
  insertTableRow,
  pasteTableCells,
  kindOf,
  moveTab,
  notify,
  now,
  openConnDialog,
  openInspector,
  openMenu,
  openQuery,
  openScript,
  pinResult,
  closeCompare,
  compareWithCurrent,
  revertTableChange,
  showPlan,
  showPinned,
  unpinResult,
  reloadTable,
  renameTab,
  revertTable,
  runActive,
  saveScript,
  saveSettings,
  saveTable,
  completionTables,
  openTableFromSql,
  followForeignKey,
  erSchemaPath,
  openErDiagram,
  foreignKeyOf,
  foreignKeys,
  selectTab,
  serverOf,
  setActiveResult,
  setGridColumnOrder,
  takeArrivingColumnOrder,
  setState,
  setTabConnection,
  setTableFilter,
  setTableSection,
  startExport,
  state,
  switchDatabase,
  tableDirty,
  toggleInspector,
  updateSql,
  countTable,
  reloadTableSafe,
  rerunActive,
  startSelectionExport,
  startTableExport,
  setTableSort,
  upsertTableFilter,
  type ColumnFilter,
  type SqlTab,
  type Tab,
  type TableTab,
} from "../state";
import { engineOf, type Cell } from "../types";
import { api, isTauri } from "../api";
import { CodeView, SqlEditor } from "./Editor";
import { TabLink } from "./LinkDot";
import { RECONNECTING_TEXT, markTab, tabLink } from "../connStatus";
import { DataGrid, type GridApi } from "./Grid";
import { askAi } from "../ai";
import { startImport } from "../importer";
import { openRowHistory, resultHistoryBlocked, tableHistoryBlocked } from "../rowHistory";
import { openTestData } from "../testDataRun";
import { withShortcut } from "../commands";
import { isDocumentEngine, unsupportedReason } from "../engineCompat";
import { resolvedFor, scopeText } from "../variableStore";
import { libraryDirty, saveToLibrary, scriptById } from "../library";
import { claimTabDrop, endTabDrag, incomingDrag, otherFullWindows, sendTab, startTabDrag } from "../windows";
import { aiBadgeTitle } from "../mcpApp";
import { flipList, leaveOnCleanup } from "../motion";
import { followDragGhost, ghostCard, previewLines } from "../dnd";
import { hintOnce, hintReady } from "../hints";
import { insertionGap, reorderTarget, windowName } from "../windowModel";
import { openFkLookup } from "../fkLookup";
import { outputRows, outputText } from "../outputLog";
import { FilterChips, FilterEditor, newFilter, type FilterDraft } from "./TableFilters";
import { EnvChip, EnvStrip, TxIndicator, TxTabBadge } from "./ConsoleSafety";
import { envOf } from "../environment";

export function Workspace() {
  return (
    <section class="center">
      <TabBar />
      <div class="panes">
        <For each={state.tabs}>
          {(tab) => (
            <div class="pane-host" classList={{ active: tab.id === state.activeTabId }}>
              <Show when={tab.kind === "sql"} fallback={<TablePane tab={tab as TableTab} />}>
                <SqlPane tab={tab as SqlTab} />
              </Show>
            </div>
          )}
        </For>
        <Show when={!state.tabs.length && state.ready}>
          <Welcome />
        </Show>
      </div>
    </section>
  );
}

// ---------------------------------------------------------------- tabs

function TabBar() {
  const [dragFrom, setDragFrom] = createSignal(-1);
  const [renaming, setRenaming] = createSignal("");
  /** The tab was dropped on this tab bar (a reorder): it does not go to another window. */
  let droppedHere = false;
  let bar: HTMLDivElement | undefined;
  /** While a tab is dragged over this bar (or, from another window, over this window): where it would land. */
  const [gap, setGap] = createSignal<number | null>(null);
  const tabEls = () => (bar ? [...bar.querySelectorAll<HTMLElement>(":scope > .tab:not([data-leave])")] : []);
  // Tabs glide to their new place when one closes, opens or moves (motion.ts).
  flipList(tabEls, () => state.tabs.map((tab) => tab.id).join());

  /** The gap under the pointer: over the bar, between the tabs it is between; elsewhere in the window, the end. */
  const gapAt = (event: DragEvent) => {
    const rect = bar?.getBoundingClientRect();
    if (!rect || event.clientY < rect.top || event.clientY > rect.bottom) return state.tabs.length;
    return insertionGap(tabEls().map((el) => { const r = el.getBoundingClientRect(); return r.left + r.width / 2; }), event.clientX);
  };
  /** Where the insertion line goes for a gap (in the bar's scrolled content). */
  const lineX = (at: number) => {
    const els = tabEls();
    if (!els.length) return 0;
    const el = els[Math.min(at, els.length - 1)];
    return at < els.length ? el.offsetLeft : el.offsetLeft + el.offsetWidth;
  };

  // A tab dragged from another window: anywhere over this one it can be let go (at the end, or where the line is).
  createEffect(() => {
    if (!incomingDrag()) {
      setGap(null);
      return;
    }
    // The dragged tab's card follows the pointer over this window too (the source window draws it over its own).
    const content = incomingDrag()?.card;
    const card = content ? ghostCard(content) : undefined;
    if (card) {
      card.style.display = "none";
      document.body.appendChild(card);
    }
    const over = (event: DragEvent) => {
      event.preventDefault();
      if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
      setGap(gapAt(event));
      if (card) {
        card.style.display = "";
        card.style.left = `${event.clientX + 14}px`;
        card.style.top = `${event.clientY + 14}px`;
      }
    };
    const leave = (event: DragEvent) => {
      if (event.relatedTarget) return;
      setGap(null);
      if (card) card.style.display = "none";
    };
    const drop = (event: DragEvent) => {
      event.preventDefault();
      claimTabDrop(gapAt(event));
      setGap(null);
      card?.remove();
    };
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", leave);
    window.addEventListener("drop", drop);
    onCleanup(() => {
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", leave);
      window.removeEventListener("drop", drop);
      card?.remove();
    });
  });

  // The first time a window has two tabs: a word on tearing them off (once, ever), said here once Gib is here.
  createEffect(on(() => state.tabs.length >= 2 && hintReady(), (two) => two && isTauri() && hintOnce("tab-tearoff", "Arrastra una pestaña fuera de la ventana para abrirla en una ventana nueva (o clic derecho › «Abrir en ventana nueva»).")));

  function menu(event: MouseEvent, tab: Tab) {
    // Another window, or a new one: the tab goes on there with its session as it is.
    const windows = isTauri()
      ? [
          { separator: true },
          { label: "Abrir en ventana nueva", hint: "o arrástrala fuera", run: () => void sendTab(tab.id, null) },
          ...otherFullWindows().map((w) => ({ label: `Mover a ${windowName(w.label)}${w.title ? ` (${w.title})` : ""}`, run: () => void sendTab(tab.id, w.label) })),
        ]
      : [];
    openMenu(event, [
      { label: "Cerrar", command: "close-tab", run: () => void closeTab(tab.id) },
      { label: "Cerrar las demás", run: () => void closeOtherTabs(tab.id) },
      { separator: true },
      { label: "Renombrar", disabled: tab.kind !== "sql", run: () => setRenaming(tab.id) },
      { label: "Duplicar consola", disabled: tab.kind !== "sql", run: () => tab.kind === "sql" && openQuery(tab.connId, tab.sql, `${tab.title} (2)`) },
      ...(tab.kind === "table" && tab.obj.kind === "table" ? [{ separator: true }, { label: "Generar datos de prueba…", run: () => void openTestData(tab.connId, tab.obj) }] : []),
      ...windows,
    ]);
  }

  // Tabs keep a readable width and the bar scrolls (App.css): the active tab is brought into view, and the wheel
  // scrolls the bar sideways (its scrollbar is hidden).
  createEffect(() => {
    const id = state.activeTabId;
    queueMicrotask(() => bar?.querySelector<HTMLElement>(`.tab[data-id="${CSS.escape(id)}"]`)?.scrollIntoView({ block: "nearest", inline: "nearest" }));
  });

  return (
    <div
      class="tabbar"
      ref={bar}
      role="tablist"
      classList={{ "drop-in": Boolean(incomingDrag()) }}
      onWheel={(event) => {
        if (!bar || bar.scrollWidth <= bar.clientWidth || event.deltaX) return;
        bar.scrollLeft += event.deltaY;
      }}
      onDblClick={(event) => event.target === event.currentTarget && openQuery(activeSql()?.connId ?? null)}
      onDragOver={(event) => {
        // A tab of this bar being moved (another window's is handled by the window, above).
        if (dragFrom() < 0) return;
        event.preventDefault();
        if (event.dataTransfer) event.dataTransfer.dropEffect = "move";
        setGap(gapAt(event));
      }}
      onDragLeave={(event) => dragFrom() >= 0 && !bar?.contains(event.relatedTarget as Node | null) && setGap(null)}
      onDrop={(event) => {
        if (dragFrom() < 0) return;
        event.preventDefault();
        event.stopPropagation();
        droppedHere = true;
        const to = reorderTarget(dragFrom(), gapAt(event));
        if (to !== null) moveTab(dragFrom(), to);
        setGap(null);
        setDragFrom(-1);
      }}
    >
      <For each={state.tabs}>
        {(tab, index) => {
          const conn = () => connectionById(tab.connId);
          const dirty = () => tab.kind === "table" && tableDirty(tab);
          const tx = () => tab.kind === "sql" && tab.inTransaction;
          const busy = () => (tab.kind === "sql" ? tab.running : tab.loading);
          return (
            <div
              class="tab"
              ref={leaveOnCleanup("tab")}
              data-flip={tab.id}
              role="tab"
              data-id={tab.id}
              aria-selected={tab.id === state.activeTabId}
              classList={{ on: tab.id === state.activeTabId, dragging: dragFrom() === index(), "ai-opened": Boolean(tab.aiOpenedAt), env: Boolean(tab.connId && envOf(conn())) }}
              draggable={renaming() !== tab.id}
              onDragStart={(event) => {
                setDragFrom(index());
                droppedHere = false;
                event.dataTransfer?.setData("application/x-celer-tab", tab.id);
                if (event.dataTransfer) event.dataTransfer.effectAllowed = "move";
                // The ghost under the pointer (it follows it out of the window too): the title, where it is connected
                // and a few lines of what it holds.
                // Only those few lines: the card goes to every window through the core, and a console may hold megabytes.
                const preview = previewLines(tab.kind === "sql" ? tab.sql : `${tab.qualified}\n${tab.rows.length.toLocaleString()} filas cargadas`);
                const where = [conn()?.name, tab.database].filter(Boolean).join(" · ") || "Sin conexión";
                const card = { title: tab.title, detail: where, preview, color: tab.connId ? connColor(conn()) : undefined };
                followDragGhost(event, card);
                // Out of the window it goes to another one, or to a new one where it is let go (the window it passes over draws the card).
                startTabDrag(tab.id, tab.title, { preview, color: tab.connId ? connColor(conn()) : undefined }, card);
              }}
              onDragEnd={() => {
                setDragFrom(-1);
                setGap(null);
                void endTabDrag(tab.id, droppedHere);
              }}
              onMouseDown={(event) => {
                if (event.button === 1) {
                  event.preventDefault();
                  void closeTab(tab.id);
                } else if (event.button === 0) selectTab(tab.id);
              }}
              onDblClick={() => tab.kind === "sql" && setRenaming(tab.id)}
              onContextMenu={(event) => menu(event, tab)}
              title={`${tab.title}${conn() ? ` · ${conn()!.name}` : ""}${envOf(conn()) ? ` · ${envOf(conn())!.label}` : ""}${tab.database ? ` · ${tab.database}` : ""}${isTauri() ? "\nArrástrala fuera de la ventana para abrirla en una ventana nueva" : ""}`}
            >
              <span class="tab-strip" style={{ background: tab.connId ? connColor(conn()) : "transparent" }} />
              <ObjIcon kind={tab.kind === "table" ? (tab.obj.kind === "view" ? "view" : "table") : tab.title.endsWith(".sql") ? "file" : "console"} size={14} />
              <TabLink tab={tab} />
              <Show when={renaming() === tab.id} fallback={<span class="tab-title">{tab.title}</span>}>
                <input
                  class="tab-rename"
                  value={tab.title}
                  ref={(el) => queueMicrotask(() => el.select())}
                  onKeyDown={(event) => {
                    event.stopPropagation();
                    if (event.key === "Enter") {
                      renameTab(tab.id, event.currentTarget.value);
                      setRenaming("");
                    }
                    if (event.key === "Escape") setRenaming("");
                  }}
                  onBlur={(event) => {
                    renameTab(tab.id, event.currentTarget.value);
                    setRenaming("");
                  }}
                />
              </Show>
              <Show when={tab.aiOpenedAt}><span class="ai-badge" title={aiBadgeTitle(tab)}><Sparkles size={10} /></span></Show>
              <Show when={busy()}><span class="tab-spinner" /></Show>
              <Show when={dirty() && !busy()}><span class="tab-dirty" title="Cambios sin guardar" /></Show>
              <Show when={tx()}><TxTabBadge tab={tab as SqlTab} /></Show>
              <button
                type="button"
                class="tab-close"
                title={withShortcut("Cerrar", "close-tab")}
                onMouseDown={(event) => event.stopPropagation()}
                onClick={(event) => {
                  event.stopPropagation();
                  void closeTab(tab.id);
                }}
              >
                <X size={12} />
              </button>
            </div>
          );
        }}
      </For>
      <Show when={gap() !== null}>
        <span class="tab-drop-line" style={{ left: `${lineX(gap()!) - 1}px` }} aria-hidden="true" />
      </Show>
      <button type="button" class="tab-new" title={withShortcut("Nueva consola", "new-console")} onClick={() => openQuery(activeSql()?.connId ?? null)}>
        <Plus size={14} />
      </button>
    </div>
  );
}

// ---------------------------------------------------------------- console

function ConnectionPicker(props: { tab: SqlTab }) {
  const conn = () => connectionById(props.tab.connId);
  const session = () => (props.tab.connId ? state.sessions[props.tab.connId] : undefined);
  return (
    <div class="ctx-pickers">
      <button
        type="button"
        class="picker"
        title="Conexión de esta consola"
        onClick={(event) =>
          openMenu(
            event,
            state.connections.length
              ? [
                  ...state.connections.map((item) => ({
                    label: `${item.id === props.tab.connId ? "● " : ""}${item.name}`,
                    hint: engineOf(item.kind).label,
                    run: () => void setTabConnection(props.tab.id, item.id),
                  })),
                  { separator: true },
                  { label: "Nueva conexión…", run: () => openConnDialog() },
                ]
              : [{ label: "Nueva conexión…", run: () => openConnDialog() }],
          )
        }
      >
        <Show when={conn()} fallback={<span class="muted">Sin conexión</span>}>
          <EngineIcon kind={conn()!.kind} size={14} server={serverOf(conn()!.id)} />
          <span class="picker-dot" style={{ background: session() ? connColor(conn()) : "var(--text-faint)" }} />
          <span>{conn()!.name}</span>
        </Show>
        <ChevronDown size={12} />
      </button>
      <Show when={conn()}>
        <button
          type="button"
          class="picker"
          title="Base de datos"
          disabled={!session()}
          onClick={(event) => {
            const dbs = session()?.databases ?? [];
            openMenu(event, dbs.length ? dbs.map((name) => ({ label: `${name === props.tab.database ? "● " : ""}${name}`, run: () => void switchDatabase(name) })) : [{ label: "Sin bases de datos", disabled: true }]);
          }}
        >
          <ObjIcon kind="database" size={13} />
          <span>{props.tab.database || session()?.database || "—"}</span>
          <ChevronDown size={12} />
        </button>
      </Show>
      <EnvChip conn={conn()} />
      <Show when={conn()?.readOnly}><span class="tag">Solo lectura</span></Show>
      <Show when={conn() && !session() && !state.connecting[conn()!.id]}>
        <button type="button" class="btn tiny" onClick={() => void connect(conn()!.id)}>Conectar</button>
      </Show>
    </div>
  );
}

function SqlPane(props: { tab: SqlTab }) {
  let paneRef: HTMLDivElement | undefined;
  const pinned = () => (props.tab.activePinned ? props.tab.pinned.find((pin) => pin.id === props.tab.activePinned) : undefined);
  const current = () => (props.tab.activeResult >= 0 ? props.tab.results[props.tab.activeResult] : undefined);
  /** What the grid shows: a pinned result, or the current one. */
  const result = () => pinned()?.result ?? current();
  /** The engine has no plan Celer reads (Informix, generic ODBC): the button says so instead of failing. */
  const planMissing = () => (props.tab.connId ? unsupportedReason("plan", kindOf(props.tab.connId)) : null);
  // MongoDB sessions have no manual transactions: no Auto/Manual switch, commit or rollback.
  const txMissing = () => (props.tab.connId ? unsupportedReason("transactions", kindOf(props.tab.connId)) : null);
  // Quick filter over the rows already loaded (any column contains the text, case-insensitive).
  const [filterOpen, setFilterOpen] = createSignal(false);
  const [filterText, setFilterText] = createSignal("");
  const [filterApplied, setFilterApplied] = createSignal("");
  let filterTimer = 0;
  const typeFilter = (text: string) => {
    setFilterText(text);
    window.clearTimeout(filterTimer);
    filterTimer = window.setTimeout(() => setFilterApplied(text.trim().toLowerCase()), 160);
  };
  const closeFilter = () => {
    window.clearTimeout(filterTimer);
    setFilterOpen(false);
    setFilterText("");
    setFilterApplied("");
  };
  onCleanup(() => window.clearTimeout(filterTimer));
  // Lower-cased text of each row, built once per set of rows (not on every keystroke of the filter).
  const rowTexts = createMemo(() => {
    if (!filterOpen()) return null;
    return (result()?.rows ?? []).map((row) => row.map((cell) => (isNullCell(cell) ? "" : cellText(cell).toLowerCase())).join("\u0000"));
  });
  const shownRows = createMemo(() => {
    const rows = result()?.rows ?? [];
    const needle = filterApplied();
    const texts = rowTexts();
    if (!needle || !texts) return rows;
    return rows.filter((_, i) => texts[i]?.includes(needle));
  });
  const filtering = () => Boolean(filterApplied());
  // Pinned or filtered rows never page in more by themselves (a filter would keep asking for pages). One memo: the grid
  // reads it while painting and in event handlers, where an inline condition would create a memo on every read.
  const gridHasMore = createMemo(() => Boolean(result()?.hasMore) && !pinned() && !filtering());
  /** Export what is on show: a pinned result re-runs its own SQL; the quick filter is a view and is not applied. */
  const exportShown = () => {
    if (filtering()) notify("Se exportan todas las filas", "info", "El filtro rápido solo cambia lo que ves; la exportación vuelve a leer la consulta completa.");
    void startExport(pinned()?.sql);
  };
  const gridResults = createMemo(() => props.tab.results.map((item, index) => ({ item, index })));
  /** This pinned result is one of the two being compared. */
  const comparing = (pinId: string) => {
    const c = props.tab.compare;
    return Boolean(c && [c.base, c.other].some((ref) => ref.kind === "pin" && ref.tabId === props.tab.id && ref.pinId === pinId));
  };

  const elapsedLive = () => (props.tab.running && props.tab.startedAt ? now() - props.tab.startedAt : null);
  // Ln/Col in the status bar follow the editor only while this console is active: on activation, from its saved cursor.
  createEffect(() => {
    if (props.tab.id !== state.activeTabId) return;
    untrack(() => {
      const sql = props.tab.sql;
      const at = Math.min(props.tab.cursor, sql.length);
      let line = 1;
      for (let i = sql.indexOf("\n"); i >= 0 && i < at; i = sql.indexOf("\n", i + 1)) line++;
      setState("cursorPos", { line, col: at - (sql.lastIndexOf("\n", at - 1) + 1) + 1 });
    });
  });
  // What the session does besides the statement (SQL Server reading the rest of the previous result to keep a
  // transaction or #temp tables; any engine opening a new connection after a cut): asked every half second while it
  // runs. While it reconnects the tab's dot says so too; the run's answer then says how it went.
  const [progress, setProgress] = createSignal<string | null>(null);
  createEffect(() => {
    const sessionId = props.tab.running ? props.tab.sessionId : null;
    const tabId = props.tab.id;
    setProgress(null);
    if (!sessionId) return;
    const timer = window.setInterval(() => {
      void api()
        .sessionProgress(sessionId)
        .then((text) => {
          const running = props.tab.running;
          setProgress(running ? text : null);
          if (running && text === RECONNECTING_TEXT && tabLink(props.tab).link !== "reconnecting") markTab(tabId, "reconnecting", { note: "" });
        })
        .catch(() => setProgress(null));
    }, 500);
    onCleanup(() => {
      window.clearInterval(timer);
      // Ended without a word on the connection (an error of the statement itself): it is up again.
      const tab = state.tabs.find((t) => t.id === tabId);
      if (tab && tabLink(tab).link === "reconnecting") markTab(tabId, "on");
    });
  });

  function resize(event: MouseEvent) {
    event.preventDefault();
    const rect = paneRef!.getBoundingClientRect();
    const move = (ev: MouseEvent) => setState("settings", "editorRatio", Math.min(0.85, Math.max(0.12, (ev.clientY - rect.top) / rect.height)));
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      void saveSettings({ editorRatio: state.settings.editorRatio });
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }

  return (
    <div class="pane" ref={paneRef}>
      <EnvStrip conn={connectionById(props.tab.connId)} />
      <div class="pane-toolbar">
        <Show
          when={!props.tab.running}
          fallback={
            <button type="button" class="tb-btn stop" title={withShortcut("Detener", "stop")} onClick={() => void cancelActive()}>
              <Square size={13} fill="currentColor" /> <span>Detener</span>
            </button>
          }
        >
          <button type="button" class="tb-btn run" title={withShortcut("Ejecutar sentencia o selección", "run")} onClick={() => { gib("mouse-run"); void runActive("statement"); }}>
            <Play size={14} fill="currentColor" /> <span>Ejecutar</span>
          </button>
        </Show>
        <button type="button" class="tb-icon" title={withShortcut("Ejecutar script completo", "run-script")} disabled={props.tab.running} onClick={() => void runActive("script")}>
          <PlayCircle size={16} />
        </button>
        <button
          type="button"
          class="tb-icon"
          title={planMissing() ?? withShortcut("Plan de ejecución", "explain")}
          disabled={props.tab.running || Boolean(planMissing())}
          onClick={() => void runActive("explain")}
        >
          <Gauge size={16} />
        </button>
        <Show when={!txMissing()}>
        <span class="tb-sep" />
        <div class="tx-toggle" title="Modo de transacción">
          <button type="button" classList={{ on: props.tab.autocommit }} onClick={() => !props.tab.autocommit && void changeAutocommit(true)}>Auto</button>
          <button type="button" classList={{ on: !props.tab.autocommit }} onClick={() => props.tab.autocommit && void changeAutocommit(false)}>Manual</button>
        </div>
        <button type="button" class="tb-icon commit" title={withShortcut("Commit", "commit")} disabled={!props.tab.inTransaction} onClick={() => void commitActive(false)}>
          <Check size={16} />
        </button>
        <button type="button" class="tb-icon rollback" title={withShortcut("Rollback", "rollback")} disabled={!props.tab.inTransaction} onClick={() => void commitActive(true)}>
          <Undo2 size={16} />
        </button>
        <TxIndicator tab={props.tab} />
        </Show>
        <span class="tb-sep" />
        <Show when={!isDocumentEngine(kindOf(props.tab.connId))}>
          <button type="button" class="tb-icon secondary" title={withShortcut("Formatear SQL", "format")} onClick={formatActive}>
            <AlignLeft size={16} />
          </button>
        </Show>
        <button type="button" class="tb-icon secondary" title={withShortcut("Abrir script", "open")} onClick={() => void openScript()}>
          <FolderOpen size={16} />
        </button>
        <button type="button" class="tb-icon secondary" title={withShortcut("Guardar script", "save")} onClick={() => void saveScript()}>
          <Save size={16} />
        </button>
        <button
          type="button"
          class="tb-icon secondary lib-save"
          classList={{ dirty: Boolean(props.tab.libraryId && libraryDirty(props.tab.libraryId)) }}
          title={withShortcut(props.tab.libraryId && scriptById(props.tab.libraryId) ? `Guardar los cambios en la biblioteca («${scriptById(props.tab.libraryId)!.name}»)` : "Guardar en la biblioteca de scripts", "save-library")}
          onClick={() => void saveToLibrary()}
        >
          <BookmarkPlus size={16} />
        </button>
        <span class="spacer" />
        <ConnectionPicker tab={props.tab} />
      </div>
      <div class="editor-wrap" data-focus-region="editor" style={{ height: `${state.settings.editorRatio * 100}%` }}>
        <SqlEditor
          doc={props.tab.sql}
          revision={props.tab.revision}
          cursor={props.tab.cursor}
          kind={kindOf(props.tab.connId)}
          tables={completionTables(props.tab)}
          snippets={allSnippets(kindOf(props.tab.connId), state.settings.snippets)}
          variables={resolvedFor(props.tab)}
          variableScope={(variable) => scopeText(variable, props.tab.connId)}
          keymap={state.settings.keymap}
          prefs={{
            font: state.settings.editorFont,
            tabSize: state.settings.tabSize,
            indentSpaces: state.settings.indentSpaces,
            wordWrap: state.settings.wordWrap,
            lineNumbers: state.settings.lineNumbers,
            autocomplete: state.settings.autocomplete,
            autocompleteDelay: state.settings.autocompleteDelay,
            keywordCase: state.settings.keywordCase,
          }}
          defaultSchema={kindOf(props.tab.connId) === "postgres" ? "public" : kindOf(props.tab.connId) === "mssql" ? "dbo" : undefined}
          onOpenTable={(table) => openTableFromSql(props.tab, table)}
          fontSize={state.settings.editorFontSize}
          onDoc={(sql, cursor, selection) => updateSql(props.tab.id, sql, cursor, selection)}
          onCursor={(line, col) => props.tab.id === state.activeTabId && setState("cursorPos", { line, col })}
          onRun={() => void runActive("statement")}
          onRunAll={() => void runActive("script")}
          onExplain={() => void runActive("explain")}
          onCancel={() => void cancelActive()}
          onFormat={formatActive}
        />
        <Show when={!props.tab.connId && state.connections.length}>
          <div class="editor-hint">
            Esta consola no tiene conexión ·{" "}
            <button type="button" class="link" onClick={(event) => openMenu(event, state.connections.map((item) => ({ label: item.name, hint: engineOf(item.kind).label, run: () => void setTabConnection(props.tab.id, item.id) })))}>
              elegir conexión
            </button>
          </div>
        </Show>
      </div>
      <div class="hsplit" onMouseDown={resize} />
      <div class="results" data-focus-region="results">
        <div class="results-head">
          <button type="button" class="rtab" classList={{ on: props.tab.activeResult === -1 && !props.tab.activePinned && !props.tab.activePlan && !props.tab.compare, error: Boolean(props.tab.error) }} onClick={() => setActiveResult(props.tab.id, -1)}>
            <Show when={props.tab.error} fallback={<FileCode2 size={13} />}><CircleAlert size={13} /></Show>
            <span class="rtab-label">Salida</span>
            <Show when={props.tab.output.length}><small>{props.tab.output.length}</small></Show>
          </button>
          <For each={gridResults()}>
            {({ item, index }) => (
              <button type="button" class="rtab" classList={{ on: index === props.tab.activeResult && !props.tab.activePinned && !props.tab.activePlan && !props.tab.compare }} onClick={() => setActiveResult(props.tab.id, index)}>
                <Show when={item.columns.length} fallback={<Rows3 size={13} />}><ObjIcon kind="table" size={13} /></Show>
                <span class="rtab-label">{item.columns.length ? `Resultado ${gridResults().filter((r) => r.item.columns.length && r.index <= index).length}` : "Actualización"}</span>
                <small>{item.columns.length ? `${item.rows.length.toLocaleString()}${item.hasMore ? "+" : ""}` : (item.rowsAffected ?? 0).toLocaleString()}</small>
              </button>
            )}
          </For>
          <Show when={props.tab.plan}>
            <button type="button" class="rtab" classList={{ on: props.tab.activePlan }} title={props.tab.plan!.sql} onClick={() => showPlan(props.tab.id)}>
              <Gauge size={13} /> <span class="rtab-label">Plan</span>
            </button>
          </Show>
          <For each={props.tab.pinned}>
            {(pin) => (
              <span class="rtab pinned" classList={{ on: pin.id === props.tab.activePinned || comparing(pin.id) }} title={`Resultado fijado: se conserva al volver a ejecutar\n${pin.sql}`}>
                <button type="button" class="rtab-main" onClick={() => showPinned(props.tab.id, pin.id)}>
                  <Pin size={12} />
                  {pin.title}
                  <small>{pin.result.rows.length.toLocaleString()}{pin.partial ? "+" : ""}</small>
                </button>
                <button type="button" class="rtab-close" classList={{ on: comparing(pin.id) }} title="Comparar con el resultado actual" onClick={() => (comparing(pin.id) ? closeCompare(props.tab.id) : compareWithCurrent(props.tab.id, pin.id))}><GitCompare size={11} /></button>
                <button type="button" class="rtab-close" title="Quitar este resultado fijado" onClick={() => unpinResult(props.tab.id, pin.id)}><X size={11} /></button>
              </span>
            )}
          </For>
          <span class="spacer" />
          <Show when={filterOpen()}>
            <span class="result-filter">
              <ListFilter size={13} />
              <input
                value={filterText()}
                placeholder="Filtrar filas cargadas…"
                spellcheck={false}
                ref={(el) => queueMicrotask(() => el.focus())}
                onInput={(event) => typeFilter(event.currentTarget.value)}
                onKeyDown={(event) => event.key === "Escape" && (event.stopPropagation(), closeFilter())}
              />
              <button type="button" class="icon-btn tiny" title="Quitar el filtro (Esc)" onClick={closeFilter}><X size={12} /></button>
            </span>
          </Show>
          <Show when={props.tab.running}>
            <span class="running-timer"><span class="pulse" /><span class="running-text">Ejecutando… {formatMs(elapsedLive())}<Show when={progress()}>{(text) => <> · {text()}</>}</Show></span></span>
          </Show>
          <Show when={!props.tab.running && !props.tab.activePlan && !props.tab.compare && result()?.columns.length}>
            <span class="muted small">
              <Show when={filtering()} fallback={<>{rowsLabel(result()?.rows.length ?? 0, result()?.hasMore)}{pinned() ? "" : ` · ${formatMs(props.tab.elapsedMs)}`}</>}>
                {shownRows().length.toLocaleString()} de {rowsLabel(result()?.rows.length ?? 0, result()?.hasMore)}
              </Show>
            </span>
            <Show when={!filterOpen()}>
              <button type="button" class="tb-icon" title="Filtrar las filas cargadas" onClick={() => setFilterOpen(true)}><ListFilter size={15} /></button>
            </Show>
            <Show when={!pinned()}>
              <button type="button" class="tb-icon" title="Fijar resultado (se conserva al volver a ejecutar)" onClick={() => pinResult(props.tab.id)}><Pin size={14} /></button>
            </Show>
            <button type="button" class="tb-icon" title="Comparar con… (otro resultado de esta consola, de otra o de una tabla abierta)" onClick={(event) => pickComparison(props.tab.id, event)}><GitCompare size={14} /></button>
            <Show when={result()?.hasMore && !pinned() && !filtering()}>
              <button type="button" class="tb-icon" title="Cargar la siguiente página" onClick={() => void fetchMore(props.tab.id)}><ArrowDownToLine size={15} /></button>
              <button type="button" class="btn tiny" title="Cargar todas las filas" onClick={() => void fetchAll(props.tab.id)}>Cargar todo</button>
            </Show>
          </Show>
          <button type="button" class="tb-icon" title="Volver a ejecutar" disabled={!props.tab.lastSql || props.tab.running} onClick={() => void rerunActive()}><RefreshCw size={14} /></button>
          <button type="button" class="tb-icon" title="Exportar…" disabled={!props.tab.connId} onClick={exportShown}><Download size={15} /></button>
          <button type="button" class="tb-icon" title="Panel de valor / registro" classList={{ on: state.inspectorOpen && state.inspectorMode !== "history" }} onClick={() => toggleInspector("value")}><PanelRight size={15} /></button>
        </div>
        <Show when={props.tab.running && !props.tab.results.length}>
          <div class="progress-bar" />
        </Show>
        <Switch>
          <Match when={props.tab.compare}>
            <ResultCompare tab={props.tab} />
          </Match>
          <Match when={props.tab.activePlan && props.tab.plan}>
            {(view) => <PlanView tab={props.tab} plan={view().plan} sql={view().sql} />}
          </Match>
          <Match when={props.tab.activeResult === -1 && !pinned()}>
            <OutputLog tab={props.tab} />
          </Match>
          <Match when={result() && !result()!.columns.length}>
            <div class="affected">
              <CircleCheck size={28} />
              <div>
                <strong>{rowsLabel(result()?.rowsAffected ?? 0)} {(result()?.rowsAffected ?? 0) === 1 ? "afectada" : "afectadas"}</strong>
                <span>{formatMs(props.tab.elapsedMs)}{props.tab.inTransaction ? " · pendiente de commit" : ""}</span>
              </div>
            </div>
          </Match>
          <Match when={result()}>
            <DataGrid
              columns={result()?.columns ?? []}
              rows={shownRows()}
              resetKey={`${props.tab.runId}:${props.tab.activeResult}:${props.tab.activePinned ?? ""}`}
              rowsKey={filterApplied()}
              busyKey={props.tab.id}
              hasMore={gridHasMore()}
              loading={props.tab.running}
              dialect={kindOf(props.tab.connId)}
              onNeedMore={() => !pinned() && !filtering() && void fetchMore(props.tab.id)}
              onExport={exportShown}
              onExportRows={(data) => startSelectionExport(props.tab.id, data)}
              rowHistory={{ blocked: resultHistoryBlocked(props.tab.connId), open: () => {} }}
              onActivate={() => openInspector("value")}
              onColumnOrder={(order) => setGridColumnOrder(props.tab.id, order)}
              initialColumnOrder={() => takeArrivingColumnOrder(props.tab.id)}
            />
          </Match>
        </Switch>
      </div>
    </div>
  );
}

function OutputLog(props: { tab: SqlTab }) {
  let host: HTMLDivElement | undefined;
  // Newest first: the run just made is the top line. A new entry brings the view back up to it.
  const rows = createMemo(() => outputRows(props.tab.output));
  createEffect(on(() => props.tab.output[props.tab.output.length - 1], () => host && (host.scrollTop = 0), { defer: true }));
  return (
    <div class="output" ref={host}>
      <Show when={props.tab.output.length}>
        <div class="out-head">
          <span class="muted small">Lo más reciente arriba</span>
          <button type="button" class="link small" onClick={() => void copyText(outputText(props.tab.output), "Salida copiada")}>copiar todo</button>
        </div>
      </Show>
      <Show when={!props.tab.output.length}>
        <div class="output-empty">
          {/* Waiting for you to run something: at his laptop. */}
          <Show when={gibShows("empty")}><Gib size={72} pose="laptop" mood="idle" /></Show>
          <p>
            <kbd>Ctrl</kbd>+<kbd>Intro</kbd> ejecuta la sentencia bajo el cursor o la selección.
            <br />
            <kbd>Ctrl</kbd>+<kbd>Mayús</kbd>+<kbd>Intro</kbd> ejecuta el script entero.
          </p>
        </div>
      </Show>
      <For each={rows()}>
        {({ entry, latest, fixable }) => (
          <div class="out-entry" classList={{ error: !entry.ok, latest }}>
            <span class="out-icon">{entry.ok ? <CircleCheck size={14} /> : <CircleAlert size={14} />}</span>
            <div class="out-body">
              <div class="out-meta">
                <time>{new Date(entry.at).toLocaleTimeString()}</time>
                <Show when={latest}><span class="out-latest">última</span></Show>
                <code title={entry.sql}>{entry.sql.replace(/\s+/g, " ").slice(0, 220)}</code>
                <button type="button" class="link small" onClick={() => void copyText(entry.sql, "SQL copiado")}>copiar</button>
                <Show when={fixable}>
                  <button type="button" class="link small ai-link" onClick={() => void askAi("fix")}>✦ Corregir con IA</button>
                </Show>
              </div>
              <pre class="out-text">{entry.text}</pre>
            </div>
          </div>
        )}
      </For>
    </div>
  );
}

// ---------------------------------------------------------------- table viewer

const SQL_SECTIONS = [["data", "Datos"], ["columns", "Columnas"], ["indexes", "Índices"], ["keys", "Claves"], ["ddl", "DDL"]] as const;
const MONGO_SECTIONS = [["data", "Datos"], ["columns", "Campos"], ["indexes", "Índices"], ["ddl", "Script"]] as const;

function TablePane(props: { tab: TableTab }) {
  const editable = () => canEdit(props.tab);
  const conn = () => connectionById(props.tab.connId);
  const rows = createMemo(() => displayRows(props.tab));
  const pkCols = createMemo(() => props.tab.columnsMeta.map((col, index) => (col.primaryKey ? index : -1)).filter((index) => index >= 0));
  // Grid columns that belong to a foreign key (Ctrl+click jumps to the referenced row).
  const linkCols = createMemo(() => {
    const fkCols = new Set(foreignKeys(props.tab).flatMap((fk) => fk.columns));
    return props.tab.gridCols.map((col, index) => (fkCols.has(col.name) ? index : -1)).filter((index) => index >= 0);
  });
  const changes = () => Object.keys(props.tab.edits).length + props.tab.deleted.length + props.tab.inserts.length;
  const [where, setWhere] = createSignal(props.tab.where);
  const [orderBy, setOrderBy] = createSignal(props.tab.orderBy);
  const apply = () => setTableFilter(props.tab.id, where(), orderBy());
  let whereInput: HTMLInputElement | undefined;
  // Checked while typing: "click" on engines where double quotes name columns, LIKE without wildcards.
  // MongoDB: the filter and the sort are documents ({ estado: "A" }, { creado: -1 }), not SQL.
  const mongo = () => kindOf(props.tab.connId) === "mongo";
  /** The structure tab: a collection's sampled fields (not the fields of the documents the filter shows). */
  const structure = () => (mongo() && props.tab.fieldsMeta.length ? props.tab.fieldsMeta : props.tab.columnsMeta);
  const hints = createMemo(() => (mongo() ? [] : whereHints(where(), props.tab.columnsMeta.map((col) => col.name), kindOf(props.tab.connId))));
  const useFix = (fixed: string, run = false) => {
    setWhere(fixed);
    if (run || props.tab.where.trim()) apply();
    else whereInput?.focus();
  };
  // When the engine's error points inside the WHERE, select that spot in the box.
  createEffect(() => {
    const at = props.tab.errorAt;
    if (at === null || !whereInput) return;
    const text = whereInput.value;
    let from = at;
    let to = at;
    while (from > 0 && /[\w"'$]/.test(text[from - 1])) from--;
    while (to < text.length && /[\w"'$]/.test(text[to])) to++;
    queueMicrotask(() => {
      whereInput?.focus();
      whereInput?.setSelectionRange(from, Math.max(to, from + 1));
    });
  });
  let gridApi: GridApi | undefined;
  const [draft, setDraft] = createSignal<FilterDraft | null>(null);
  const openFilter = (filter: ColumnFilter, el?: HTMLElement) => {
    const rect = el?.getBoundingClientRect();
    setDraft({ filter, x: rect ? rect.left : window.innerWidth / 2 - 180, y: rect ? rect.bottom + 6 : 160 });
  };

  return (
    <div class="pane" data-focus-region="results">
      <EnvStrip conn={conn()} />
      <div class="pane-toolbar table-head">
        <ObjIcon kind={props.tab.obj.kind === "view" ? "view" : "table"} size={16} />
        <strong class="obj-title">{props.tab.qualified}</strong>
        <span class="tag">{props.tab.obj.kind === "view" ? "vista" : mongo() ? "colección" : "tabla"}</span>
        <Show when={conn()}>
          <span class="muted small">
            <span class="picker-dot" style={{ background: connColor(conn()) }} /> <span class="conn-name" title={conn()!.name}>{conn()!.name}</span>
          </span>
          <EnvChip conn={conn()} tiny />
        </Show>
        <span class="spacer" />
        <div class="seg">
          {/* MongoDB: fields instead of columns, no foreign keys, and the collection's createCollection/createIndex script instead of DDL. */}
          <For each={mongo() ? MONGO_SECTIONS : SQL_SECTIONS}>
            {([id, label]) => (
              <button
                type="button"
                classList={{ on: props.tab.section === id }}
                ref={(el) => createEffect(() => props.tab.section === id && el.scrollIntoView({ block: "nearest", inline: "nearest" }))}
                onClick={() => setTableSection(props.tab.id, id)}
              >
                {label}
                <Show when={id === "columns" && structure().length}><small>{structure().length}</small></Show>
                <Show when={id === "indexes" && props.tab.indexes.length}><small>{props.tab.indexes.length}</small></Show>
                <Show when={id === "keys" && props.tab.keys.length}><small>{props.tab.keys.length}</small></Show>
              </button>
            )}
          </For>
        </div>
      </div>
      <Show when={props.tab.error}>
        <div class="banner error">
          <CircleAlert size={15} />
          <span class="banner-text">
            {props.tab.error}
            <Show when={hints().find((hint) => hint.kind === "dquote")}>
              {(hint) => <small class="banner-hint">{hint().message}</small>}
            </Show>
            <Show when={props.tab.rows.length}>
              <small class="banner-hint muted">La tabla muestra los datos de la consulta anterior.</small>
            </Show>
          </span>
          <Show when={hints().find((hint) => hint.kind === "dquote")}>
            {(hint) => <button type="button" class="btn tiny primary" onClick={() => useFix(hint().fixed, true)}>Corregir y reintentar</button>}
          </Show>
          <button type="button" class="btn tiny" onClick={() => void reloadTable(props.tab.id, true)}>Reintentar</button>
        </div>
      </Show>
      <Switch>
        <Match when={props.tab.section === "data"}>
          <div class="data-toolbar">
            <button type="button" class="tb-icon" title={withShortcut("Recargar", "reload-table")} onClick={() => void reloadTableSafe(props.tab.id)}><RefreshCw size={14} class={props.tab.loading ? "spin" : ""} /></button>
            <Show when={editable()}>
              <span class="tb-sep" />
              <button type="button" class="tb-icon" title="Añadir fila (Alt+Insert)" onClick={() => insertTableRow(props.tab.id)}><Plus size={15} /></button>
              <button type="button" class="tb-icon" title="Eliminar filas seleccionadas (Supr)" onClick={() => gridApi?.deleteSelected()}><Minus size={15} /></button>
              <button type="button" class="tb-icon" title="Revertir cambios" disabled={!changes()} onClick={() => revertTable(props.tab.id)}><Undo2 size={14} /></button>
              <button type="button" class="tb-btn submit" title="Guardar cambios (Ctrl+Intro)" disabled={!changes()} onClick={() => void saveTable(props.tab.id)}>
                <Check size={14} /> <span>Guardar{changes() ? ` (${changes()})` : ""}</span>
              </button>
            </Show>
            <span class="tb-sep" />
            <button type="button" class="tb-btn filter" classList={{ on: props.tab.filters.some((item) => item.enabled) }} title="Añadir un filtro por columna" disabled={!props.tab.columnsMeta.length} onClick={(event) => openFilter(newFilter(props.tab), event.currentTarget)}>
              <Filter size={13} /> <span>Filtro{props.tab.filters.length ? ` (${props.tab.filters.filter((item) => item.enabled).length})` : ""}</span>
            </button>
            <div class="filter-field" classList={{ warn: hints().length > 0, err: props.tab.errorAt !== null }}>
              <span>{mongo() ? "find" : "WHERE"}</span>
              <input
                ref={whereInput}
                value={where()}
                placeholder={mongo() ? '{ estado: "A", total: { $gt: 100 } }' : "id > 100 AND estado = 'ok'"}
                spellcheck={false}
                onInput={(event) => setWhere(event.currentTarget.value)}
                onKeyDown={(event) => event.key === "Enter" && apply()}
              />
              <Show when={props.tab.where}><button type="button" class="icon-btn tiny" title="Quitar filtro" onClick={() => { setWhere(""); setTableFilter(props.tab.id, "", orderBy()); }}><X size={12} /></button></Show>
            </div>
            <div class="filter-field narrow">
              <span>{mongo() ? "sort" : "ORDER BY"}</span>
              <input value={orderBy()} placeholder={mongo() ? "{ _id: -1 }" : "1 DESC"} spellcheck={false} onInput={(event) => setOrderBy(event.currentTarget.value)} onKeyDown={(event) => event.key === "Enter" && apply()} />
            </div>
            <span class="spacer" />
            <span class="muted small">
              {props.tab.loading && !props.tab.rows.length ? "Cargando…" : rowsLabel(props.tab.rows.length, props.tab.hasMore)}
              <Show when={props.tab.elapsedMs !== null}> · {formatMs(props.tab.elapsedMs)}</Show>
            </span>
            <Show when={props.tab.totalCount !== null} fallback={
              <button type="button" class="btn tiny" title="Contar todas las filas que cumplen los filtros" disabled={props.tab.counting || !props.tab.columnsMeta.length} onClick={() => void countTable(props.tab.id)}>{props.tab.counting ? "Contando…" : "Contar"}</button>
            }>
              <span class="tag count" title="Filas que cumplen los filtros">{props.tab.totalCount!.toLocaleString()} en total</span>
            </Show>
            <Show when={props.tab.hasMore}>
              <button type="button" class="btn tiny" onClick={() => void fetchAll(props.tab.id)}>Cargar todo</button>
            </Show>
            <Show when={!editable() && props.tab.columnsMeta.length}>
              <span class="tag" title={conn()?.readOnly ? "Conexión de solo lectura" : props.tab.obj.kind === "view" ? "Las vistas no se editan" : "Sin clave primaria"}>solo lectura</span>
            </Show>
            <Show when={editable()}>
              <button type="button" class="tb-icon" title="Importar datos (CSV, JSON, Excel)…" onClick={() => void startImport(props.tab.connId, props.tab.obj)}><Upload size={15} /></button>
            </Show>
            <button type="button" class="tb-icon" title="Exportar con los filtros actuales…" disabled={!props.tab.baseSelect} onClick={() => startTableExport(props.tab.id)}><Download size={15} /></button>
            <button type="button" class="tb-icon" title="Panel de valor / registro" classList={{ on: state.inspectorOpen && state.inspectorMode !== "history" }} onClick={() => toggleInspector("record")}><PanelRight size={15} /></button>
          </div>
          <Show when={hints().length && !props.tab.error}>
            <div class="where-hints">
              <For each={hints()}>
                {(hint) => (
                  <div class="where-hint" classList={{ info: hint.kind === "like" }}>
                    <Lightbulb size={13} />
                    <span>{hint.message}</span>
                    <button type="button" class="btn tiny" onClick={() => useFix(hint.fixed)}>{hint.fixLabel}</button>
                  </div>
                )}
              </For>
            </div>
          </Show>
          <FilterChips tab={props.tab} onEdit={(filter, el) => openFilter(filter, el)} onAdd={(el) => openFilter(newFilter(props.tab), el)} />
          <Show when={draft()}>{(d) => <FilterEditor tab={props.tab} draft={d()} onClose={() => setDraft(null)} />}</Show>
          <Show when={props.tab.loading && !props.tab.rows.length}><div class="progress-bar" /></Show>
          <DataGrid
            columns={props.tab.gridCols}
            rows={rows()}
            resetKey={props.tab.gridCols}
            busyKey={props.tab.id}
            linkCols={linkCols()}
            linkLabel={(col) => {
              const fk = foreignKeyOf(props.tab, props.tab.gridCols[col]?.name ?? "");
              return fk ? fk.target.name : "";
            }}
            onFollow={(source, col) => {
              const fk = foreignKeyOf(props.tab, props.tab.gridCols[col]?.name ?? "");
              if (!fk) return;
              const row: Record<string, Cell> = {};
              const data = rows()[source] ?? [];
              props.tab.gridCols.forEach((c, i) => (row[c.name] = data[i] ?? null));
              void followForeignKey(props.tab, fk, row);
            }}
            pkCols={pkCols()}
            deleted={props.tab.deleted}
            edits={props.tab.edits}
            insertStart={props.tab.rows.length}
            hasMore={props.tab.hasMore}
            loading={props.tab.loading}
            editable={editable()}
            tableName={props.tab.qualified}
            dialect={kindOf(props.tab.connId)}
            api={(value) => (gridApi = value)}
            onEdit={(row, col, value) => editCell(props.tab.id, row, col, value)}
            lookup={(col) => {
              const name = props.tab.gridCols[col]?.name ?? "";
              const fk = foreignKeyOf(props.tab, name);
              return fk && fk.columns.length === 1 ? openFkLookup(props.tab, name) : null;
            }}
            onNeedMore={() => void fetchMore(props.tab.id)}
            onDelete={(list) => deleteTableRows(props.tab.id, list)}
            onClone={(row) => insertTableRow(props.tab.id, row)}
            onInsert={() => insertTableRow(props.tab.id)}
            onPaste={(cells) => pasteTableCells(props.tab.id, cells)}
            onRevert={(row, col) => revertTableChange(props.tab.id, row, col)}
            sortState={props.tab.sort}
            onSortChange={(sort) => setTableSort(props.tab.id, sort)}
            onFilter={(quick) => upsertTableFilter(props.tab.id, { ...newFilter(props.tab, props.tab.gridCols[quick.col]?.name, quick.op, quick.value), enabled: true })}
            onExport={() => startTableExport(props.tab.id)}
            onExportRows={(data) => startSelectionExport(props.tab.id, data)}
            rowHistory={{
              blocked: tableHistoryBlocked(props.tab),
              rowBlocked: (row) => (row >= props.tab.rows.length ? "Fila nueva: todavía no está en la base de datos" : null),
              open: (row) => openRowHistory(props.tab, row),
            }}
            onSave={() => void saveTable(props.tab.id)}
            onColumnFilter={(col) => openFilter(newFilter(props.tab, props.tab.gridCols[col]?.name, "in"))}
            onActivate={() => openInspector("value")}
            onColumnOrder={(order) => setGridColumnOrder(props.tab.id, order)}
            initialColumnOrder={() => takeArrivingColumnOrder(props.tab.id)}
          />
          <Show when={changes()}>
            <div class="changes-bar">
              <span class="tab-dirty" />
              {changes()} {changes() === 1 ? "cambio pendiente" : "cambios pendientes"}
              <span class="spacer" />
              <button type="button" class="btn tiny" onClick={() => revertTable(props.tab.id)}>Revertir</button>
              <button type="button" class="btn tiny primary" onClick={() => void saveTable(props.tab.id)}>Revisar y guardar</button>
            </div>
          </Show>
        </Match>
        <Match when={props.tab.section === "columns"}>
          <div class="meta-scroll">
            <table class="meta">
              <thead>
                <tr><th>#</th><th>{mongo() ? "Campo" : "Columna"}</th><th>Tipo</th><th>Nulos</th><th>Por defecto</th><th>Clave</th></tr>
              </thead>
              <tbody>
                <For each={structure()}>
                  {(col, index) => (
                    <tr>
                      <td class="num">{index() + 1}</td>
                      <td><span class="cell-icon"><ObjIcon kind={col.primaryKey ? "pkcolumn" : "column"} size={14} /> <b>{col.name}</b></span></td>
                      <td><code>{col.typeName}</code></td>
                      <td>{col.nullable ? <span class="muted">null</span> : <span>not null</span>}</td>
                      <td><code class="muted">{col.default ?? ""}</code></td>
                      <td>{col.primaryKey ? <span class="tag key">PK</span> : ""}{col.identity ? <span class="tag">auto</span> : ""}</td>
                    </tr>
                  )}
                </For>
              </tbody>
            </table>
          </div>
        </Match>
        <Match when={props.tab.section === "indexes" || props.tab.section === "keys"}>
          <div class="meta-scroll">
            {/* What points to the table is not in its keys: the diagram shows both ways. */}
            <Show when={props.tab.section === "keys" && props.tab.obj.kind === "table"}>
              <div class="keys-actions">
                <button type="button" class="btn tiny" title="La tabla y las tablas que enlazan sus claves foráneas, en los dos sentidos" onClick={() => void openErDiagram(props.tab.connId, erSchemaPath(props.tab.connId, props.tab.obj, props.tab.database), props.tab.obj)}>
                  Diagrama de relaciones
                </button>
              </div>
            </Show>
            <Show when={(props.tab.section === "indexes" ? props.tab.indexes : props.tab.keys).length} fallback={<p class="meta-empty">{props.tab.section === "indexes" ? "Sin índices" : "Sin claves foráneas"}</p>}>
              <table class="meta">
                <thead><tr><th>Nombre</th><th>Definición</th><Show when={props.tab.section === "keys"}><th /></Show></tr></thead>
                <tbody>
                  <For each={props.tab.section === "indexes" ? props.tab.indexes : props.tab.keys}>
                    {(node) => {
                      const fk = () => (props.tab.section === "keys" ? foreignKeys(props.tab).find((item) => item.name === node.name) : undefined);
                      return (
                        <tr classList={{ "fk-row": Boolean(fk()) }} onDblClick={() => fk() && void followForeignKey(props.tab, fk()!)}>
                          <td><span class="cell-icon"><ObjIcon kind={node.kind} size={14} /> <b>{node.name}</b></span></td>
                          <td><code>{node.detail}</code></td>
                          <Show when={props.tab.section === "keys"}>
                            <td class="fk-action">
                              <Show when={fk()}>
                                <button type="button" class="btn tiny" title="Abrir la tabla referenciada (doble clic en la fila)" onClick={() => void followForeignKey(props.tab, fk()!)}>
                                  Abrir {fk()!.target.name} <ArrowRight size={12} />
                                </button>
                              </Show>
                            </td>
                          </Show>
                        </tr>
                      );
                    }}
                  </For>
                </tbody>
              </table>
            </Show>
          </div>
        </Match>
        <Match when={props.tab.section === "ddl"}>
          <div class="ddl-view">
            <div class="ddl-actions">
              <button type="button" class="btn tiny" onClick={() => void copyText(props.tab.ddl, "DDL copiado")}>Copiar</button>
              {/* A console on this connection and database with the DDL, to change or run it (#111: the old «DDL en consola»). */}
              <button
                type="button"
                class="btn tiny"
                disabled={!props.tab.ddl}
                title="Abre el DDL en una consola nueva de esta conexión"
                onClick={() => openQuery(props.tab.connId, props.tab.ddl, `${props.tab.obj.name}.sql`, { database: props.tab.obj.database || props.tab.database || undefined })}
              >
                Abrir en consola
              </button>
            </div>
            <CodeView doc={props.tab.ddl} kind={kindOf(props.tab.connId)} />
          </div>
        </Match>
      </Switch>
    </div>
  );
}

// ---------------------------------------------------------------- welcome

function greeting() {
  const hour = new Date().getHours();
  if (hour < 6) return "Trabajando tarde";
  if (hour < 13) return "Buenos días";
  if (hour < 21) return "Buenas tardes";
  return "Buenas noches";
}

function Welcome() {
  const [mood, setMood] = createSignal<"wave" | "idle" | "love">("wave");
  onMount(() => {
    const timer = window.setTimeout(() => setMood("idle"), 1800);
    return () => window.clearTimeout(timer);
  });
  const recent = () => state.connections.slice(0, 6);
  // Late at night he greets you just out of bed (the Monday pose).
  const lateNight = () => isLate(new Date());
  return (
    <div class="welcome">
      <div class="welcome-inner">
        <div class="welcome-hero">
          <Show when={gibShows("empty")}><Gib size={112} pose={lateNight() ? "monday" : "poker"} mood={mood()} onClick={() => { setMood("love"); window.setTimeout(() => setMood("idle"), 1400); }} /></Show>
          <div>
            <h1>{greeting()}</h1>
            <p>SQL rápido para cualquier base de datos.</p>
          </div>
        </div>
        <Show when={recent().length}>
          <h3>Conexiones</h3>
          <div class="welcome-conns">
            <For each={recent()}>
              {(conn) => (
                <button type="button" class="conn-card" onClick={() => { const id = openQuery(conn.id); void id; if (!state.sessions[conn.id]) void connect(conn.id); }}>
                  <EngineIcon kind={conn.kind} size={22} server={serverOf(conn.id)} />
                  <span>
                    <b>{conn.name}</b>
                    <small>{engineOf(conn.kind).label}{conn.host ? ` · ${conn.host}` : ""}</small>
                  </span>
                  <Show when={state.sessions[conn.id]}><i class="conn-dot on" style={{ background: connColor(conn) }} /></Show>
                </button>
              )}
            </For>
          </div>
        </Show>
        <h3>Empezar</h3>
        <div class="welcome-actions">
          <button type="button" class="action-card" onClick={() => openConnDialog()}>
            <Plus size={18} />
            <span><b>Nueva conexión</b><small>PostgreSQL, MySQL, SQL Server, SQLite…</small></span>
            <kbd>Ctrl+Alt+N</kbd>
          </button>
          <button type="button" class="action-card" onClick={() => openQuery(state.connections[0]?.id ?? null)}>
            <FileCode2 size={18} />
            <span><b>Nueva consola</b><small>Escribe y ejecuta SQL</small></span>
            <kbd>Ctrl+Mayús+L</kbd>
          </button>
          <button type="button" class="action-card" onClick={() => void openScript()}>
            <FolderOpen size={18} />
            <span><b>Abrir script</b><small>Un fichero .sql del disco</small></span>
            <kbd>Ctrl+O</kbd>
          </button>
          <button type="button" class="action-card" onClick={() => setState({ paletteOpen: true, paletteMode: "all" })}>
            <span class="kbd-glyph">⇧⇧</span>
            <span><b>Buscar en todo</b><small>Tablas, acciones y ajustes</small></span>
            <kbd>Mayús Mayús</kbd>
          </button>
        </div>
      </div>
    </div>
  );
}

export function inspectText(value: unknown) {
  return isNullCell(value as never) ? "NULL" : cellText(value as never);
}
