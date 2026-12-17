import { CalendarDays } from "lucide-solid";
import { documentValue } from "../mongo";
import { createEffect, createMemo, createSignal, For, on, onCleanup, onMount, Show, untrack } from "solid-js";
import { raw } from "../raw";
import { easeTowards, identityOrder, inOrder, inverseOrder, isIdentity, isPermutation, layoutByColumn, moveColumn, slideGap, type ColumnOrder } from "../columnOrder";
import { endBusy, nextPaint, startBusy } from "../busy";
import { BusyOverlay } from "./BusyOverlay";
import { cellText, isNullCell, quoteIdentFor, resultToText, sqlLiteral, uniqueNames } from "../sql";
import { cellLabel } from "../cellFormat";
import { Gib } from "../gib/Gib";
import { gibOverhang } from "../gib/overhang";
import { gibShows, copyText, openMenu, reducedMotion, rowHeight, setState, state, uiScale, type GridStats, type MenuItem } from "../state";
import type { Cell, ColumnInfo } from "../types";
import type { LookupItem, LookupSession } from "../fkLookup";
import { parseCsv, pastedValue } from "../importFormats";
import { clickRows, hasRow, rowCount, rowList, type RowRanges } from "../gridSelection";
import { isToggleClick } from "../treeSelect";

// The header row and the canvas text follow Tamaño de la interfaz (13 px is 1:1), like the rest of the app.
const headH = () => Math.round(30 * uiScale());
/** A canvas font size scaled with the interface size. */
const fpx = (n: number) => `${(n * uiScale()).toFixed(2)}px`;
const MIN_W = 56;
const MAX_AUTO_W = 420;
/** Pixels a header is dragged before it moves the column (less is a click: select it). */
const MOVE_THRESHOLD = 6;
/** Width of the band at each side where a column being moved scrolls the grid. */
const EDGE_ZONE = 32;

interface Pos {
  row: number;
  col: number;
}

export type CopyFormat = "tsv" | "tsv-head" | "csv" | "json" | "markdown" | "xml" | "insert" | "in" | "where";

export interface GridProps {
  columns: ColumnInfo[];
  rows: Cell[][];
  /** Stable identity for the data set; changing it resets sort, widths, column order and selection. */
  resetKey?: unknown;
  /** The rows changed but not the result (a quick filter): selection and vertical scroll reset, sort and widths stay. */
  rowsKey?: unknown;
  /** Undo the pending changes of a row (col null) or of one cell. */
  onRevert?: (row: number, col: number | null) => void;
  /** Tab id: long operations show the busy overlay (Gib + Cancel) over this grid. */
  busyKey?: string;
  /** Foreign-key columns: Ctrl+click or the context menu jump to the referenced row. */
  linkCols?: number[];
  linkLabel?: (col: number) => string;
  onFollow?: (row: number, col: number) => void;
  pkCols?: number[];
  deleted?: number[];
  edits?: Record<string, string | null>;
  /** `edits` holds the previous values (comparisons): hovering a marked cell shows it. */
  editsAreBefore?: boolean;
  insertStart?: number;
  hasMore?: boolean;
  loading?: boolean;
  editable?: boolean;
  tableName?: string;
  /** Engine of the data, for identifier quoting and literals in copy-as-SQL. */
  dialect?: string;
  onEdit?: (row: number, col: number, value: string | null) => void;
  /** Values to pick from while editing a column (a foreign key's referenced rows); null when it has none. */
  lookup?: (col: number) => Promise<LookupSession | null> | null;
  onNeedMore?: () => void;
  onDelete?: (rows: number[]) => void;
  onClone?: (row: number) => void;
  onInsert?: () => void;
  onFilter?: (filter: { col: number; op: "eq" | "ne" | "contains" | "null" | "not-null"; value: string }) => void;
  onColumnFilter?: (col: number) => void;
  /** Controlled sorting (server side). When set, the grid does not sort rows itself. */
  sortState?: { col: number; dir: 1 | -1 } | null;
  onSortChange?: (sort: { col: number; dir: 1 | -1 } | null) => void;
  onExport?: () => void;
  /** «Exportar selección…»: the selected rows and columns, in screen order, as the grid holds them. */
  onExportRows?: (data: { columns: ColumnInfo[]; rows: Cell[][]; gridColumns: number }) => void;
  /**
   * «Historial de la fila» in the row menu: `blocked` disables it with the reason (engine, protocol, no key), and
   * `rowBlocked` for one row (a new one); `open` gets the row's index in `rows`.
   */
  rowHistory?: { blocked: string | null; rowBlocked?: (row: number) => string | null; open: (row: number) => void };
  /** Shift+Enter or a double click on a read-only cell: the grid has put the cell and its row (in screen order) in the inspector state. */
  onActivate?: (row: number, col: number) => void;
  /** The column order changed (headers dragged): null when it is the query's own again. */
  onColumnOrder?: (order: ColumnOrder | null) => void;
  /** An order to start with (a tab moved from another window), asked once per result; used when it fits its columns. */
  initialColumnOrder?: () => ColumnOrder | null | undefined;
  /**
   * Ctrl+V in an editable grid: the block on the clipboard (copied from Excel: tab-separated) goes into the cells
   * from the active one rightwards and down, each value read for its column; a `row` past the rows shown is new.
   */
  onPaste?: (cells: { row: number; col: number; value: string | null }[]) => void;
  /** Ctrl+Enter in an editable grid (table viewer): review and save the pending changes. */
  onSave?: () => void;
  api?: (api: GridApi) => void;
}

export interface GridApi {
  deleteSelected: () => void;
  focus: () => void;
}

interface Palette {
  fg: string;
  muted: string;
  faint: string;
  line: string;
  /** Drag and drop: the insertion line and the dragged header's border (--dnd-line, shared with tabs and the explorer). */
  dnd: string;
  head: string;
  headFg: string;
  sel: string;
  selStrong: string;
  accent: string;
  alt: string;
  bg: string;
  modified: string;
  inserted: string;
  deleted: string;
  warning: string;
  success: string;
  danger: string;
  match: string;
  key: string;
  number: string;
  /** Cell text by kind (Editor de tema › Tabla de resultados). */
  nullFg: string;
  date: string;
  boolTrue: string;
  boolFalse: string;
  mono: string;
  sans: string;
}

let probe: HTMLSpanElement | null = null;

/** Characters that may not take one monospace cell (CJK, emoji, symbols…): text with them is measured, not counted. */
const WIDE_CHARS = /[^\u0000-ɏ]/;

/** `text` cut (with "…") to fit `maxW` pixels in the context's current font, and its width. */
function fitText(ctx: CanvasRenderingContext2D, text: string, maxW: number): [string, number] {
  const full = ctx.measureText(text).width;
  if (full <= maxW) return [text, full];
  const chars = Array.from(text);
  let lo = 0;
  let hi = chars.length;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (ctx.measureText(`${chars.slice(0, mid).join("")}…`).width <= maxW) lo = mid;
    else hi = mid - 1;
  }
  const cut = `${chars.slice(0, lo).join("")}…`;
  return [cut, ctx.measureText(cut).width];
}

/** Resolves a custom property (which may hold var() or color-mix()) to a concrete colour the canvas understands. */
function resolveColor(name: string, fallback: string) {
  if (!probe) {
    probe = document.createElement("span");
    // No transition: reduced motion gives every element a 60ms one (!important), and the colour read right after
    // setting it would be the previous one, so the whole palette came out shifted (a grid of one flat colour).
    probe.style.cssText = "position:absolute;width:0;height:0;visibility:hidden;pointer-events:none;transition:none !important";
    document.body.appendChild(probe);
  }
  probe.style.color = "";
  probe.style.color = `var(${name}, ${fallback || "transparent"})`;
  return getComputedStyle(probe).color || fallback;
}

function readPalette(): Palette {
  const css = getComputedStyle(document.documentElement);
  const v = (name: string, fallback = "") => (name === "--mono" || name === "--sans" ? css.getPropertyValue(name).trim() || fallback : resolveColor(name, fallback));
  return {
    fg: v("--grid-fg", v("--text")),
    muted: v("--text-muted"),
    faint: v("--text-faint"),
    line: v("--grid-line"),
    head: v("--grid-head"),
    headFg: v("--grid-head-fg", v("--text")),
    sel: v("--grid-sel"),
    selStrong: v("--grid-sel-strong", v("--grid-sel")),
    accent: v("--accent"),
    dnd: v("--dnd-line", v("--accent")),
    alt: v("--grid-alt"),
    bg: v("--grid-bg", v("--surface")),
    modified: v("--grid-modified"),
    inserted: v("--grid-inserted"),
    deleted: v("--grid-deleted"),
    warning: v("--warning"),
    success: v("--success"),
    danger: v("--danger"),
    match: v("--grid-match"),
    key: v("--obj-key"),
    number: v("--grid-number", v("--text")),
    nullFg: v("--grid-null", v("--text-faint")),
    date: v("--grid-date", v("--text")),
    boolTrue: v("--grid-bool-true", v("--success")),
    boolFalse: v("--grid-bool-false", v("--text-faint")),
    mono: v("--mono", "monospace"),
    sans: v("--sans", "sans-serif"),
  };
}

export function DataGrid(props: GridProps) {
  let root: HTMLDivElement | undefined;
  let scroller: HTMLDivElement | undefined;
  let canvas: HTMLCanvasElement | undefined;
  let searchInput: HTMLInputElement | undefined;
  let palette: Palette | null = null;
  let charW = 7.5;
  let frame = 0;

  const [scroll, setScroll] = createSignal({ x: 0, y: 0 });
  const [viewport, setViewport] = createSignal({ w: 0, h: 0 });
  /** Width of each query column (by its index in `props.columns`): a moved column keeps its own. */
  const [widths, setWidths] = createSignal<number[]>([]);
  /**
   * Screen order of the columns: `colOrder()[i]` is the query column shown i-th. Positions (anchor, focus, editor,
   * hover) are screen columns; `src()` turns one into the query column the data, keys and callbacks use.
   */
  const [colOrder, setColOrder] = createSignal<readonly number[]>([]);
  const src = (col: number) => colOrder()[col] ?? col;
  /** A header being dragged to another place: the column, the gap it would drop at, the pointer (x in the grid). */
  const [colMove, setColMove] = createSignal<{ col: number; gap: number; x: number; grab: number } | null>(null);
  const [anchor, setAnchor] = createSignal<Pos | null>(null);
  const [focus, setFocus] = createSignal<Pos | null>(null);
  /**
   * Whole rows picked with Ctrl+click, Shift+click or Ctrl+Shift+click (#218), which need not be next to each other;
   * null while the selection is the rectangle from the anchor to the focus. The anchor is then the row clicked last
   * (where Shift ranges start) and the focus the cell the keyboard goes on from.
   */
  const [picked, setPicked] = createSignal<RowRanges | null>(null);
  const [localSort, setLocalSort] = createSignal<{ col: number; dir: 1 | -1 } | null>(null);
  const sort = () => (props.onSortChange ? props.sortState ?? null : localSort());
  const setSort = (next: { col: number; dir: 1 | -1 } | null) => (props.onSortChange ? props.onSortChange(next) : setLocalSort(next));
  const [hoverCol, setHoverCol] = createSignal(-1);
  const [editor, setEditor] = createSignal<{ row: number; col: number; value: string } | null>(null);
  /** The referenced rows offered while editing a foreign key (null: no list). */
  const [lookup, setLookup] = createSignal<{ title: string; items: LookupItem[]; index: number; loading: boolean; error: string } | null>(null);
  const [search, setSearch] = createSignal<string | null>(null);
  let drag: { col: number; startX: number; startW: number } | null = null;
  /** A header pressed without Shift: it becomes a column move once dragged past MOVE_THRESHOLD. */
  let headerPress: { col: number; startX: number; grab: number } | null = null;
  let moveClientX = 0;
  let edgeFrame = 0;
  /**
   * While a column is moved, and until it has settled: where each column is drawn (content x, by query column),
   * easing towards the layout of the order being previewed. Null when the columns are at rest.
   */
  let slide: Float64Array | null = null;
  let slideAt = 0;
  /** The query column drawn lifted above the others (dragged, or flying back into its place); -1: none. */
  let lifted = -1;
  let selecting: "cells" | "rows" | "cols" | null = null;

  const rowH = rowHeight;
  const gutter = () => Math.max(44, String(props.rows.length).length * 8 + 22);

  function computeOrder(data: Cell[][], current: { col: number; dir: 1 | -1 } | null) {
    const indexes = Array.from({ length: data.length }, (_, index) => index);
    if (!current) return indexes;
    const { col, dir } = current;
    // Keys are computed once (not inside the comparator): 200k rows sort in a fraction of the time.
    if (props.columns[col]?.kind === "number") {
      const keys = new Float64Array(data.length);
      for (let i = 0; i < data.length; i++) {
        const v = data[i]?.[col];
        keys[i] = isNullCell(v) ? NaN : typeof v === "number" ? v : Number(v);
      }
      indexes.sort((a, b) => {
        const l = keys[a];
        const r = keys[b];
        if (Number.isNaN(l)) return Number.isNaN(r) ? 0 : 1;
        if (Number.isNaN(r)) return -1;
        return (l - r) * dir;
      });
      return indexes;
    }
    const keys = data.map((row) => (isNullCell(row?.[col]) ? null : cellText(row[col])));
    const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
    indexes.sort((a, b) => {
      const l = keys[a];
      const r = keys[b];
      if (l === null) return r === null ? 0 : 1;
      if (r === null) return -1;
      return collator.compare(l, r) * dir;
    });
    return indexes;
  }

  // Cached ordering so painting does not re-sort. Big local sorts first paint the busy overlay, then sort.
  const [ordered, setOrdered] = createSignal<number[]>([]);
  let sortRun = 0;
  createEffect(() => {
    const current = props.onSortChange ? null : sort();
    const data = raw(props.rows);
    props.rows.length;
    props.columns;
    const run = ++sortRun;
    if (!current || data.length < 20_000) {
      setOrdered(computeOrder(data, current));
      return;
    }
    const key = props.busyKey;
    if (key) startBusy(key, `Ordenando ${data.length.toLocaleString()} filas`, null);
    void nextPaint().then(() => {
      if (run === sortRun) setOrdered(computeOrder(data, current));
      if (key) endBusy(key);
    });
  });

  /** Widths in screen order. */
  const shownWidths = createMemo(() => {
    const w = widths();
    return colOrder().map((col) => w[col] ?? MIN_W);
  });

  /** Left edge of each screen column, and the right edge of the last. */
  const colX = createMemo(() => {
    const xs: number[] = [];
    let x = gutter();
    for (const w of shownWidths()) {
      xs.push(x);
      x += w;
    }
    xs.push(x);
    return xs;
  });

  const contentW = () => colX()[shownWidths().length] ?? gutter();
  // Room under the last row for Gib's head (gib/overhang.ts), so it never hides the last row.
  const contentH = () => headH() + ordered().length * rowH() + (props.hasMore ? rowH() : 0) + gibOverhang();

  /** The rectangle from the anchor to the focus. */
  const rect = () => {
    const a = anchor();
    const f = focus();
    if (!a || !f) return null;
    return { r1: Math.min(a.row, f.row), r2: Math.max(a.row, f.row), c1: Math.min(a.col, f.col), c2: Math.max(a.col, f.col) };
  };

  /**
   * What is selected: screen rows and the screen columns `c1`…`c2`. The rectangle, or the picked rows with every
   * column. Copies, deletion, statistics, the export and painting all go by it.
   */
  const sel = createMemo((): { rows: RowRanges; c1: number; c2: number } | null => {
    const rows = picked();
    if (rows) return rows.length && props.columns.length ? { rows, c1: 0, c2: props.columns.length - 1 } : null;
    const r = rect();
    return r && { rows: [[r.r1, r.r2]], c1: r.c1, c2: r.c2 };
  });

  /** Whether the cell at screen row `row`, screen column `col` is selected. */
  const isSelected = (row: number, col: number) => {
    const s = sel();
    return Boolean(s && col >= s.c1 && col <= s.c2 && hasRow(s.rows, row));
  };

  /** The type shown in a column head: SQL types in lower case; BSON type names (objectId, binData) as MongoDB spells them, like the side panel. */
  const headType = (type: string) => (props.dialect === "mongo" ? type : type.toLowerCase());

  function measureWidths() {
    const ctx = canvas?.getContext("2d");
    if (!ctx) return props.columns.map(() => 120);
    ctx.font = `600 ${fpx(12)} ${palette?.sans ?? "sans-serif"}`;
    const names = props.columns.map((col) => ctx.measureText(col.name).width);
    ctx.font = `${fpx(11)} ${palette?.sans ?? "sans-serif"}`;
    const heads = props.columns.map((col, index) => names[index] + (col.typeName ? Math.min(150, ctx.measureText(headType(col.typeName)).width + 6) : 0) + 40 + ((props.pkCols ?? []).includes(index) ? 15 : 0));
    ctx.font = `${fpx(12.5)} ${palette?.mono ?? "monospace"}`;
    charW = ctx.measureText("M").width || 7.5;
    const sample = raw(props.rows).slice(0, 300);
    return props.columns.map((_, index) => {
      let longest = 4 * charW;
      for (const row of sample) {
        const value = row[index];
        if (isNullCell(value)) continue;
        const text = cellText(value).slice(0, 80);
        const textW = WIDE_CHARS.test(text) ? ctx.measureText(text).width : text.length * charW;
        if (textW > longest) longest = textW;
      }
      return Math.round(Math.min(MAX_AUTO_W, Math.max(MIN_W, heads[index], longest + 22)));
    });
  }

  /** The widths last measured for the result (a column still at its own was not resized by hand). */
  let autoWidths: number[] = [];

  /** Measures the result's columns and gives every column its measured width. */
  function measureAll() {
    autoWidths = measureWidths();
    setWidths(autoWidths);
  }

  function refreshPalette() {
    const before = palette;
    palette = readPalette();
    // A theme with another font: the text no longer fits the widths (and cell size) measured for the old one. The
    // columns still at their measured width are measured again; one resized by hand keeps its width.
    if (before && (before.mono !== palette.mono || before.sans !== palette.sans) && autoWidths.length) refitFont();
  }

  function refitFont() {
    const old = autoWidths;
    const next = measureWidths();
    autoWidths = next;
    setWidths(widths().map((width, index) => (width === old[index] ? next[index] : width)));
  }

  function schedule() {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      paint();
    });
  }

  function paint() {
    if (!canvas || !scroller) return;
    if (!palette) refreshPalette();
    const p = palette!;
    const dpr = window.devicePixelRatio || 1;
    const width = scroller.clientWidth;
    const height = scroller.clientHeight;
    if (canvas.width !== Math.floor(width * dpr) || canvas.height !== Math.floor(height * dpr)) {
      canvas.width = Math.max(1, Math.floor(width * dpr));
      canvas.height = Math.max(1, Math.floor(height * dpr));
      canvas.style.width = `${width}px`;
      canvas.style.height = `${height}px`;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = p.bg;
    ctx.fillRect(0, 0, width, height);
    const RH = rowH();
    const G = gutter();
    const cols = shownWidths();
    const xs = colX();
    const order = colOrder();
    const rows = ordered();
    const data = raw(props.rows);
    const view = scroll();
    const start = Math.max(0, Math.floor(view.y / RH));
    const end = Math.min(rows.length, start + Math.ceil((height - headH()) / RH) + 2);
    const s = sel();
    const f = focus();
    const query = search()?.toLowerCase() || "";
    const deleted = new Set(props.deleted ?? []);
    const zebra = state.settings.zebra;
    // Ajustes › Resultados: how values read (display only; copies and edits keep the server's value).
    const display = { nullText: state.settings.nullText, dateFormat: state.settings.dateFormat, numberFormat: state.settings.numberFormat, maxCellChars: state.settings.maxCellChars };
    const fontCell = `${fpx(12.5)} ${p.mono}`;
    const fontItalic = `italic ${fpx(12.5)} ${p.mono}`;
    ctx.textBaseline = "middle";

    // Columns slide while one is dragged (and while it settles): each is drawn where the slide has it.
    const sliding = advanceSlide(width);
    const slid = slide;
    const at = (col: number) => (slid ? slid[order[col] ?? col] : xs[col]) - view.x;
    // The screen columns drawn in the flow, left to right; the lifted one is drawn last, above the others.
    const shown: number[] = [];
    if (slid) {
      for (let col = 0; col < cols.length; col++) {
        if ((order[col] ?? col) === lifted) continue;
        const x = at(col);
        if (x + cols[col] > G && x <= width) shown.push(col);
      }
    } else {
      let c0 = 0;
      while (c0 < cols.length && xs[c0 + 1] - view.x < G) c0++;
      for (let col = c0; col < cols.length && xs[col] - view.x <= width; col++) shown.push(col);
    }

    const rowBgOf = (vr: number, source: number) => {
      if (deleted.has(source)) return p.deleted;
      if (props.insertStart !== undefined && source >= props.insertStart) return p.inserted;
      return zebra && vr % 2 === 1 ? p.alt : p.bg;
    };

    /** One cell of screen column `col` at `x` (its row's background is already there). */
    const drawCell = (col: number, x: number, y: number, source: number, rowIn: boolean) => {
      const w = cols[col];
      const isDeleted = deleted.has(source);
      const inside = rowIn && s && col >= s.c1 && col <= s.c2;
      const sc = order[col] ?? col;
      const raw = data[source]?.[sc];
      const edited = props.edits && Object.prototype.hasOwnProperty.call(props.edits, `${source}:${sc}`);
      if (edited) {
        ctx.fillStyle = p.modified;
        ctx.fillRect(x, y, w, RH);
      }
      if (inside) {
        ctx.fillStyle = p.sel;
        ctx.fillRect(x, y, w, RH);
      }
      const isNull = isNullCell(raw);
      const kind = props.columns[sc]?.kind;
      let label = cellLabel(raw, kind, display);
      if (query && !isNull && cellText(raw).toLowerCase().includes(query)) {
        ctx.fillStyle = p.match;
        ctx.fillRect(x + 1, y + 1, w - 2, RH - 2);
      }
      if (edited) {
        ctx.fillStyle = p.warning;
        ctx.fillRect(x, y, 2, RH);
      }
      if (label.includes("\n") || label.includes("\r")) label = label.replace(/\r?\n|\r/g, " ↵ ");
      ctx.font = isNull || isDeleted ? fontItalic : fontCell;
      const maxChars = Math.floor((w - 16) / charW);
      // Counting characters assumes one monospace cell each; CJK, emoji and the like are measured instead.
      let labelW: number;
      if (WIDE_CHARS.test(label)) [label, labelW] = fitText(ctx, label, w - 16);
      else {
        if (label.length > maxChars) label = maxChars > 1 ? `${label.slice(0, maxChars - 1)}…` : "…";
        labelW = label.length * charW;
      }
      if (kind === "bool" && !isNull) {
        const on = raw === true || raw === 1 || /^(true|t|1|yes|y)$/i.test(String(raw));
        ctx.fillStyle = on ? p.boolTrue : p.boolFalse;
        ctx.fillText(on ? "✓ true" : "✗ false", x + 8, y + RH / 2 + 0.5);
      } else {
        const right = kind === "number" && !isNull;
        ctx.fillStyle = isNull ? p.nullFg : right ? p.number : kind === "date" ? p.date : p.fg;
        const tx = right ? x + w - 8 - labelW : x + 8;
        ctx.fillText(label, tx, y + RH / 2 + 0.5);
        if (isDeleted) {
          ctx.strokeStyle = p.danger;
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(tx, y + RH / 2 + 0.5);
          ctx.lineTo(tx + labelW, y + RH / 2 + 0.5);
          ctx.stroke();
        }
      }
      ctx.fillStyle = p.line;
      ctx.fillRect(x + w - 1, y, 1, RH);
    };

    for (let vr = start; vr < end; vr++) {
      const source = rows[vr];
      const y = headH() + vr * RH - view.y;
      ctx.fillStyle = rowBgOf(vr, source);
      ctx.fillRect(G, y, width - G, RH);
      const rowIn = Boolean(s && hasRow(s.rows, vr));
      for (const col of shown) drawCell(col, at(col), y, source, rowIn);
      ctx.fillStyle = p.line;
      ctx.fillRect(G, y + RH - 1, width - G, 1);
    }

    // "more rows" row
    if (props.hasMore) {
      const y = headH() + rows.length * RH - view.y;
      if (y < height) {
        ctx.fillStyle = p.alt;
        ctx.fillRect(G, y, width - G, RH);
        ctx.fillStyle = p.muted;
        ctx.font = `${fpx(12)} ${p.sans}`;
        ctx.fillText(props.loading ? "Cargando más filas…" : "Hay más filas · desplázate o pulsa «Cargar todo»", G + 10, y + RH / 2);
      }
    }

    // active cell outline
    if (f && (order[f.col] ?? f.col) !== lifted) {
      const y = headH() + f.row * RH - view.y;
      const x = f.col < cols.length ? at(f.col) : -view.x;
      if (y + RH > headH() && x + (cols[f.col] ?? 0) > G) {
        ctx.save();
        ctx.beginPath();
        ctx.rect(G, headH(), width - G, height - headH());
        ctx.clip();
        ctx.strokeStyle = p.accent;
        ctx.lineWidth = 1.5;
        ctx.strokeRect(x + 0.75, y + 0.75, (cols[f.col] ?? 0) - 1.5, RH - 1.5);
        ctx.restore();
      }
    }

    // header
    const pk = new Set(props.pkCols ?? []);
    const links = new Set(props.linkCols ?? []);
    /** The header of screen column `col` at `x` (on the header background). */
    const drawHeader = (col: number, x: number) => {
      const w = cols[col];
      const sc = order[col] ?? col;
      const colSelected = s && col >= s.c1 && col <= s.c2;
      if (colSelected) {
        ctx.fillStyle = p.sel;
        ctx.fillRect(x, 0, w, headH());
      }
      ctx.save();
      ctx.beginPath();
      ctx.rect(x, 0, w - 1, headH());
      ctx.clip();
      let tx = x + 8;
      if (pk.has(sc)) {
        ctx.strokeStyle = p.key;
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.arc(tx + 3.5, headH() / 2, 2.8, 0, Math.PI * 2);
        ctx.moveTo(tx + 6.3, headH() / 2);
        ctx.lineTo(tx + 11, headH() / 2);
        ctx.moveTo(tx + 9.5, headH() / 2);
        ctx.lineTo(tx + 9.5, headH() / 2 + 2.4);
        ctx.stroke();
        tx += 15;
      }
      ctx.font = `600 ${fpx(12)} ${p.sans}`;
      ctx.fillStyle = p.headFg;
      const name = props.columns[sc].name;
      ctx.fillText(name, tx, headH() / 2 + 0.5);
      let nameW = ctx.measureText(name).width;
      if (links.has(sc)) {
        // Foreign key: a small arrow after the name (Ctrl+click a value to follow it).
        ctx.fillStyle = p.key;
        ctx.fillText("↗", tx + nameW + 4, headH() / 2 + 0.5);
        nameW += 14;
      }
      const type = props.columns[sc].typeName;
      if (type) {
        ctx.font = `${fpx(11)} ${p.sans}`;
        ctx.fillStyle = p.faint;
        ctx.fillText(headType(type), tx + nameW + 6, headH() / 2 + 0.5);
      }
      const sorted = sort()?.col === sc;
      if (sorted || (hoverCol() === col && !slid)) {
        const ax = x + w - 16;
        ctx.fillStyle = colSelected ? p.sel : p.head;
        ctx.fillRect(ax - 4, 0, 20, headH() - 1);
        ctx.fillStyle = sorted ? p.accent : p.faint;
        ctx.beginPath();
        const dir = sorted ? sort()!.dir : 1;
        const cy = headH() / 2;
        if (dir === 1) {
          ctx.moveTo(ax, cy + 2.5);
          ctx.lineTo(ax + 4, cy - 2.5);
          ctx.lineTo(ax + 8, cy + 2.5);
        } else {
          ctx.moveTo(ax, cy - 2.5);
          ctx.lineTo(ax + 4, cy + 2.5);
          ctx.lineTo(ax + 8, cy - 2.5);
        }
        ctx.fill();
      }
      ctx.restore();
      ctx.fillStyle = p.line;
      ctx.fillRect(x + w - 1, 6, 1, headH() - 12);
    };
    ctx.fillStyle = p.head;
    ctx.fillRect(0, 0, width, headH());
    for (const col of shown) drawHeader(col, at(col));
    ctx.fillStyle = p.line;
    ctx.fillRect(0, headH() - 1, width, 1);

    // gutter
    ctx.fillStyle = p.head;
    ctx.fillRect(0, headH(), G, height - headH());
    ctx.font = `${fpx(11)} ${p.mono}`;
    for (let vr = start; vr < end; vr++) {
      const source = rows[vr];
      const y = headH() + vr * RH - view.y;
      const rowSelected = s && hasRow(s.rows, vr);
      if (rowSelected) {
        ctx.fillStyle = p.sel;
        ctx.fillRect(0, y, G, RH);
      }
      const isInserted = props.insertStart !== undefined && source >= props.insertStart;
      const isDeleted = deleted.has(source);
      ctx.fillStyle = isInserted ? p.success : isDeleted ? p.danger : f && f.row === vr ? p.fg : p.faint;
      const label = isInserted ? "+" : isDeleted ? "−" : String(source + 1);
      ctx.fillText(label, G - 8 - label.length * 6.6, y + RH / 2 + 0.5);
    }
    ctx.fillStyle = p.head;
    ctx.fillRect(0, 0, G, headH());
    ctx.fillStyle = p.line;
    ctx.fillRect(G - 1, 0, 1, height);
    ctx.fillRect(0, headH() - 1, G, 1);

    // The column being moved (or settling into its place): header and visible cells lifted above the others, a
    // little transparent and with a shadow. Only the rows on screen are drawn, however long the result.
    const liftedAt = slid && lifted >= 0 ? order.indexOf(lifted) : -1;
    if (slid && liftedAt >= 0) {
      const w = cols[liftedAt];
      const gx = slid[lifted] - view.x;
      const ghostH = Math.max(headH(), Math.min(height, headH() + end * RH - view.y));
      ctx.save();
      ctx.beginPath();
      ctx.rect(G, 0, width - G, height);
      ctx.clip();
      ctx.globalAlpha = 0.86;
      ctx.shadowColor = "rgba(0, 0, 0, 0.28)";
      ctx.shadowBlur = 16;
      ctx.shadowOffsetY = 4;
      ctx.fillStyle = p.bg;
      ctx.fillRect(gx, 0, w, ghostH);
      ctx.shadowColor = "transparent";
      ctx.beginPath();
      ctx.rect(gx, 0, w, ghostH);
      ctx.clip();
      for (let vr = start; vr < end; vr++) {
        const source = rows[vr];
        const y = headH() + vr * RH - view.y;
        ctx.fillStyle = rowBgOf(vr, source);
        ctx.fillRect(gx, y, w, RH);
        drawCell(liftedAt, gx, y, source, Boolean(s && hasRow(s.rows, vr)));
        ctx.fillStyle = p.line;
        ctx.fillRect(gx, y + RH - 1, w, 1);
      }
      ctx.fillStyle = p.head;
      ctx.fillRect(gx, 0, w, headH());
      drawHeader(liftedAt, gx);
      ctx.globalAlpha = 1;
      ctx.strokeStyle = p.dnd;
      ctx.lineWidth = 1;
      ctx.strokeRect(gx + 0.5, 0.5, w - 1, ghostH - 1);
      ctx.restore();
    }
    if (sliding) schedule();
  }

  // ------------------------------------------------------------ geometry

  function local(event: MouseEvent) {
    const rect = scroller!.getBoundingClientRect();
    return { x: event.clientX - rect.left, y: event.clientY - rect.top };
  }

  function colAt(x: number) {
    const xs = colX();
    const vx = x + scroll().x;
    for (let col = 0; col < shownWidths().length; col++) {
      if (vx >= xs[col] && vx < xs[col + 1]) return col;
    }
    return -1;
  }

  function hit(event: MouseEvent) {
    const { x, y } = local(event);
    if (x > scroller!.clientWidth || y > scroller!.clientHeight) return { type: "scrollbar" as const };
    const xs = colX();
    if (y < headH()) {
      if (x < gutter()) return { type: "corner" as const };
      for (let col = 0; col < shownWidths().length; col++) {
        const edge = xs[col + 1] - scroll().x;
        if (Math.abs(x - edge) <= 4) return { type: "resize" as const, col };
      }
      const col = colAt(x);
      if (col < 0) return { type: "none" as const };
      const right = xs[col + 1] - scroll().x;
      return { type: x > right - 22 ? ("sort" as const) : ("header" as const), col };
    }
    const row = Math.floor((y - headH() + scroll().y) / rowH());
    if (row >= ordered().length) return { type: row === ordered().length && props.hasMore ? ("more" as const) : ("none" as const) };
    if (x < gutter()) return { type: "gutter" as const, row };
    const col = colAt(x);
    if (col < 0) return { type: "none" as const };
    return { type: "cell" as const, row, col };
  }

  function scrollIntoView(pos: Pos) {
    if (!scroller) return;
    const RH = rowH();
    const top = pos.row * RH;
    const viewH = scroller.clientHeight - headH();
    if (top < scroller.scrollTop) scroller.scrollTop = top;
    else if (top + RH > scroller.scrollTop + viewH) scroller.scrollTop = top + RH - viewH;
    const xs = colX();
    const left = xs[pos.col] - gutter();
    const w = shownWidths()[pos.col] ?? 0;
    const viewW = scroller.clientWidth - gutter();
    if (left < scroller.scrollLeft) scroller.scrollLeft = left;
    else if (left + w > scroller.scrollLeft + viewW) scroller.scrollLeft = Math.min(left, left + w - viewW);
  }

  function setCursor(pos: Pos, extend = false) {
    const rowCount = ordered().length;
    const colCount = props.columns.length;
    if (!rowCount || !colCount) return;
    const next = { row: clamp(pos.row, 0, rowCount - 1), col: clamp(pos.col, 0, colCount - 1) };
    setPicked(null);
    if (!extend || !anchor()) setAnchor(next);
    setFocus(next);
    scrollIntoView(next);
    if (next.row > rowCount - 20 && props.hasMore && !props.loading) props.onNeedMore?.();
  }

  /** Whole rows `from`…`to` as the rectangle (a click on a row number), the focus on the last column. */
  function selectRows(from: number, to: number) {
    const last = props.columns.length - 1;
    if (last < 0) return;
    setPicked(null);
    setAnchor({ row: from, col: 0 });
    setFocus({ row: to, col: last });
  }

  /**
   * Ctrl+click (toggle), Shift+click once rows are picked (range) or Ctrl+Shift+click (both) on screen row `row`:
   * the picked rows change, starting from what is selected now; the clicked cell becomes the anchor and the focus.
   */
  function pickRow(row: number, col: number, mods: { toggle: boolean; range: boolean }) {
    const now = sel();
    const next = clickRows(now?.rows ?? [], anchor()?.row ?? null, row, mods);
    if (!next) return;
    const pos = { row, col: clamp(col, 0, Math.max(0, props.columns.length - 1)) };
    setFocus(pos);
    // Ctrl+click on the only row selected: nothing is selected, the cursor stays there.
    if (!next.length) {
      setPicked(null);
      setAnchor(null);
      return;
    }
    // Shift+click keeps the anchor (the next Shift+click ranges from the same row); the others move it here.
    if (!mods.range || !anchor()) setAnchor(pos);
    setPicked(next);
  }

  // ------------------------------------------------------------ mouse

  function onMouseDown(event: MouseEvent) {
    if (event.button !== 0 && event.button !== 2) return;
    const target = hit(event);
    if (target.type === "scrollbar") return;
    root?.focus({ preventScroll: true });
    if (event.button === 2) {
      // A right click inside the selection keeps it (the menu acts on all of it); outside, it selects there.
      if (target.type === "cell" && !isSelected(target.row, target.col)) setCursor({ row: target.row, col: target.col });
      if (target.type === "gutter" && !(sel() && hasRow(sel()!.rows, target.row))) selectRows(target.row, target.row);
      return;
    }
    if (target.type === "resize") {
      event.preventDefault();
      const col = src(target.col);
      drag = { col, startX: event.clientX, startW: widths()[col] };
      return;
    }
    if (target.type === "sort") {
      toggleSort(src(target.col));
      return;
    }
    if (target.type === "header") {
      // A click selects the column (Shift+click or Shift+drag: several); dragging it moves it.
      event.preventDefault();
      if (event.shiftKey && anchor() && !picked()) setFocus({ row: Math.max(0, ordered().length - 1), col: target.col });
      else {
        setPicked(null);
        setAnchor({ row: 0, col: target.col });
        setFocus({ row: Math.max(0, ordered().length - 1), col: target.col });
        headerPress = { col: target.col, startX: event.clientX, grab: local(event).x + scroll().x - colX()[target.col] };
      }
      selecting = "cols";
      return;
    }
    if (target.type === "corner") {
      selectAll();
      return;
    }
    if (target.type === "gutter") {
      const toggle = isToggleClick(event);
      if (toggle || (event.shiftKey && picked())) {
        event.preventDefault();
        pickRow(target.row, focus()?.col ?? 0, { toggle, range: event.shiftKey });
        return;
      }
      const last = props.columns.length - 1;
      if (event.shiftKey && anchor()) setFocus({ row: target.row, col: last });
      else selectRows(target.row, target.row);
      selecting = "rows";
      return;
    }
    if (target.type === "more") {
      props.onNeedMore?.();
      return;
    }
    if (target.type === "cell" && (event.ctrlKey || event.metaKey) && !event.shiftKey && props.onFollow && props.linkCols?.includes(src(target.col))) {
      // Ctrl+click on a foreign-key value: jump to the referenced row (rows are picked on any other cell or the number).
      event.preventDefault();
      setCursor({ row: target.row, col: target.col });
      const source = ordered()[target.row];
      if (source !== undefined) props.onFollow(source, src(target.col));
      return;
    }
    if (target.type === "cell" && (isToggleClick(event) || (event.shiftKey && picked()))) {
      // Ctrl+click (Cmd on macOS) adds or removes the row; Shift+click, once rows are picked, the rows from the last one.
      event.preventDefault();
      pickRow(target.row, target.col, { toggle: isToggleClick(event), range: event.shiftKey });
      return;
    }
    if (target.type === "cell") {
      event.preventDefault();
      setCursor({ row: target.row, col: target.col }, event.shiftKey);
      selecting = "cells";
    }
  }

  function onMouseMove(event: MouseEvent) {
    if (drag) {
      const next = widths().slice();
      next[drag.col] = Math.max(MIN_W - 20, drag.startW + event.clientX - drag.startX);
      setWidths(next);
      return;
    }
    if (!scroller) return;
    if (headerPress && !colMove() && event.buttons & 1 && Math.abs(event.clientX - headerPress.startX) >= MOVE_THRESHOLD) {
      selecting = null;
      startSlide(headerPress.col);
      setColMove({ col: headerPress.col, gap: headerPress.col, x: event.clientX - scroller.getBoundingClientRect().left, grab: headerPress.grab });
    }
    if (colMove()) {
      moveClientX = event.clientX;
      trackMove();
      scroller.style.cursor = "grabbing";
      if (!edgeFrame) edgeFrame = requestAnimationFrame(edgeScroll);
      return;
    }
    const { y } = local(event);
    if (y < headH()) {
      const target = hit(event);
      scroller.style.cursor = target.type === "resize" ? "col-resize" : "default";
      setHoverCol(target.type === "header" || target.type === "sort" ? target.col : -1);
    } else {
      scroller.style.cursor = "default";
      if (hoverCol() !== -1) setHoverCol(-1);
    }
    // In a comparison, a changed cell tells its previous value.
    if (props.edits && props.editsAreBefore && !(event.buttons & 1)) {
      const target = y >= headH() ? hit(event) : null;
      const source = target?.type === "cell" ? ordered()[target.row] : undefined;
      const old = source !== undefined && target?.type === "cell" ? props.edits[`${source}:${src(target.col)}`] : undefined;
      const title = old === undefined ? "" : `Antes: ${old === null ? "NULL" : old.length > 300 ? `${old.slice(0, 300)}…` : old}`;
      if (scroller.title !== title) scroller.title = title;
    }
    if (!selecting || !(event.buttons & 1)) return;
    const target = hit(event);
    if (selecting === "cells" && target.type === "cell") setFocus({ row: target.row, col: target.col });
    if (selecting === "rows" && (target.type === "gutter" || target.type === "cell")) setFocus({ row: target.row, col: props.columns.length - 1 });
    if (selecting === "cols" && (target.type === "header" || target.type === "sort" || target.type === "cell")) setFocus({ row: Math.max(0, ordered().length - 1), col: target.col });
  }

  function onMouseUp() {
    drag = null;
    selecting = null;
    headerPress = null;
    const moving = colMove();
    if (moving) {
      endMove();
      moveColumnTo(moving.col, moving.gap);
    }
  }

  // ---- moving a column by its header

  /** Left edge (on screen) of the dragged column's ghost: under the pointer where it was grabbed, inside the grid. */
  function ghostLeft(moving: { col: number; x: number; grab: number }, width: number) {
    const w = shownWidths()[moving.col] ?? 0;
    return Math.max(gutter(), Math.min(width - w, moving.x - moving.grab));
  }

  /**
   * The ghost follows the mouse (and the grid scrolled under it); the gap it would drop at is where the other
   * columns slide apart.
   */
  function trackMove() {
    const moving = colMove();
    if (!moving || !scroller) return;
    const x = moveClientX - scroller.getBoundingClientRect().left;
    const left = ghostLeft({ ...moving, x }, scroller.clientWidth) + scroller.scrollLeft;
    const gap = slideGap(shownWidths(), moving.col, left, gutter());
    if (gap !== moving.gap || x !== moving.x) setColMove({ ...moving, gap, x });
  }

  /** The columns start sliding from where they are now; the one at screen position `col` is lifted. */
  function startSlide(col: number) {
    const w = widths();
    if (!slide) slide = layoutByColumn(colOrder(), (c) => w[c] ?? MIN_W, gutter());
    slideAt = 0;
    lifted = colOrder()[col] ?? col;
  }

  /**
   * One frame of the slide: the columns ease towards the order being previewed (the current one once the move has
   * ended or was cancelled), the lifted one stays under the pointer while dragged. True while anything still moves.
   */
  function advanceSlide(width: number): boolean {
    if (!slide) return false;
    const now = performance.now();
    const dt = slideAt ? Math.min(64, now - slideAt) : 16;
    slideAt = now;
    const moving = colMove();
    const w = widths();
    const order = moving ? moveColumn(colOrder(), moving.col, moving.gap) : colOrder();
    if (slide.length !== order.length) {
      slide = null;
      lifted = -1;
      return false;
    }
    const target = layoutByColumn(order, (c) => w[c] ?? MIN_W, gutter());
    if (moving && lifted >= 0) target[lifted] = ghostLeft(moving, width) + scroll().x;
    const still = easeTowards(slide, target, dt, 45, reducedMotion());
    if (moving && lifted >= 0) slide[lifted] = target[lifted];
    if (!still && !moving) {
      slide = null;
      lifted = -1;
      slideAt = 0;
    }
    return still;
  }

  function stopSlide() {
    slide = null;
    lifted = -1;
    slideAt = 0;
  }

  /** Near the left or right edge, a column being moved scrolls the grid, faster the closer it gets. */
  function edgeScroll() {
    edgeFrame = 0;
    if (!colMove() || !scroller) return;
    const x = moveClientX - scroller.getBoundingClientRect().left;
    const left = gutter() + EDGE_ZONE - x;
    const right = x - (scroller.clientWidth - EDGE_ZONE);
    const step = left > 0 ? -Math.min(24, Math.ceil(left / 2)) : right > 0 ? Math.min(24, Math.ceil(right / 2)) : 0;
    if (!step) return;
    const before = scroller.scrollLeft;
    scroller.scrollLeft = before + step;
    if (scroller.scrollLeft === before) return;
    trackMove();
    edgeFrame = requestAnimationFrame(edgeScroll);
  }

  function endMove() {
    setColMove(null);
    if (edgeFrame) cancelAnimationFrame(edgeFrame);
    edgeFrame = 0;
    if (scroller) scroller.style.cursor = "default";
  }

  /** A new screen order: the selection stays on the same columns, wherever they went. */
  function applyColumnOrder(next: readonly number[]) {
    const before = colOrder();
    if (next === before) return;
    const at = inverseOrder(next);
    const follow = (pos: Pos | null) => pos && { row: pos.row, col: at[before[pos.col] ?? pos.col] ?? pos.col };
    setColOrder(next);
    setAnchor(follow(anchor()));
    setFocus(follow(focus()));
    setEditor(null);
    if (hoverCol() !== -1) setHoverCol(-1);
  }

  function moveColumnTo(from: number, gap: number) {
    applyColumnOrder(moveColumn(colOrder(), from, gap));
  }

  function resetColumnOrder() {
    applyColumnOrder(identityOrder(props.columns.length));
  }

  function onDoubleClick(event: MouseEvent) {
    const target = hit(event);
    if (target.type === "resize") {
      autofit(src(target.col));
      return;
    }
    if (target.type === "cell") {
      if (props.editable && props.onEdit) beginEdit({ row: target.row, col: target.col });
      else activate({ row: target.row, col: target.col });
    }
  }

  function onLeave() {
    if (hoverCol() !== -1) setHoverCol(-1);
  }

  // ------------------------------------------------------------ actions

  function toggleSort(col: number, dir?: 1 | -1) {
    const current = sort();
    if (dir) setSort({ col, dir });
    else if (current?.col !== col) setSort({ col, dir: 1 });
    else if (current.dir === 1) setSort({ col, dir: -1 });
    else setSort(null);
  }

  function selectAll() {
    if (!ordered().length || !props.columns.length) return;
    setPicked(null);
    setAnchor({ row: 0, col: 0 });
    setFocus({ row: ordered().length - 1, col: props.columns.length - 1 });
  }

  function autofit(col?: number) {
    if (col === undefined) return measureAll();
    const measured = measureWidths();
    const next = widths().slice();
    next[col] = measured[col];
    setWidths(next);
  }

  function beginEdit(pos: Pos, initial?: string) {
    if (!props.editable || !props.onEdit) return;
    const source = ordered()[pos.row];
    const col = src(pos.col);
    if (source === undefined || props.deleted?.includes(source)) return;
    const current = raw(props.rows)[source]?.[col];
    if (props.columns[col]?.kind === "bool") {
      // Booleans: t / 1 / f / 0 / space set the value straight away; anything else opens the true / false picker.
      const now = boolOf(current);
      const typed = initial === undefined ? undefined : /^[t1sy]$/i.test(initial) ? true : /^[f0n]$/i.test(initial) ? false : initial === " " ? !now : undefined;
      if (typed !== undefined) {
        props.onEdit(source, col, String(typed));
        return;
      }
      scrollIntoView(pos);
      setEditor({ row: pos.row, col: pos.col, value: now === null ? "" : String(now) });
      queueMicrotask(() => root?.querySelector<HTMLElement>(".cell-editor .cell-bool")?.focus());
      return;
    }
    scrollIntoView(pos);
    setEditor({ row: pos.row, col: pos.col, value: initial ?? (isNullCell(current) ? "" : cellText(current)) });
    queueMicrotask(() => {
      const input = root?.querySelector<HTMLInputElement>(".cell-editor input:not([type=date])");
      input?.focus();
      if (initial === undefined) input?.select();
    });
  }

  /** The column being edited takes dates (not just a time of day): the editor offers a calendar. */
  const editorDate = () => {
    const current = editor();
    const col = current ? props.columns[src(current.col)] : undefined;
    return Boolean(col && col.kind === "date" && !/^time(?!stamp)/i.test(col.typeName.trim()));
  };

  // ---- foreign-key lookup: a side session lives while the cell is edited
  let lookupSession: LookupSession | null = null;
  let lookupSeq = 0;
  let lookupTimer = 0;
  /**
   * One side session per column, kept while cells of that column are being edited (Enter, Enter down a column
   * does not open a connection per row) and closed after a quiet minute, a reload of the grid or its unmount.
   */
  const lookupCache = new Map<number, { session: Promise<LookupSession | null>; idle: number }>();
  const LOOKUP_IDLE_MS = 60_000;

  function lookupFor(col: number): Promise<LookupSession | null> | null {
    let entry = lookupCache.get(col);
    if (!entry) {
      const pending = props.lookup?.(col);
      if (!pending) return null;
      entry = { session: pending, idle: 0 };
      lookupCache.set(col, entry);
      // A failed open is not kept: the next edit tries again.
      pending.catch(() => lookupCache.get(col)?.session === pending && lookupCache.delete(col));
    }
    window.clearTimeout(entry.idle);
    return entry.session;
  }

  function releaseLookups() {
    for (const [col, entry] of lookupCache) {
      window.clearTimeout(entry.idle);
      entry.idle = window.setTimeout(() => {
        if (lookupCache.get(col) !== entry) return;
        lookupCache.delete(col);
        void entry.session.then((s) => s?.close(), () => {});
      }, LOOKUP_IDLE_MS);
    }
  }

  function dropLookups() {
    for (const entry of lookupCache.values()) {
      window.clearTimeout(entry.idle);
      void entry.session.then((s) => s?.close(), () => {});
    }
    lookupCache.clear();
  }

  function closeLookup() {
    lookupSeq++;
    window.clearTimeout(lookupTimer);
    lookupSession = null;
    setLookup(null);
    releaseLookups();
  }

  async function openLookup(col: number, text: string) {
    const pending = lookupFor(col);
    if (!pending) return;
    const seq = ++lookupSeq;
    setLookup({ title: "", items: [], index: -1, loading: true, error: "" });
    try {
      const session = await pending;
      if (seq !== lookupSeq) return;
      if (!session) {
        setLookup(null);
        return;
      }
      lookupSession = session;
      setLookup((l) => l && { ...l, title: session.title });
      // The first rows of the referenced table with the cell's value highlighted; if something was typed while
      // the session opened, that search instead (nothing highlighted: Enter keeps what was typed).
      const typed = editor()?.value ?? text;
      await (typed === text ? searchLookup("", seq, text) : searchLookup(typed, seq, ""));
    } catch (err) {
      if (seq === lookupSeq) setLookup((l) => l && { ...l, loading: false, error: err instanceof Error ? err.message : String(err) });
    }
  }

  async function searchLookup(text: string, seq = lookupSeq, highlight = text) {
    const session = lookupSession;
    if (!session) return;
    setLookup((l) => l && { ...l, loading: true });
    try {
      const items = await session.search(text);
      if (seq !== lookupSeq) return;
      // Highlight the value typed (or the cell's) when it is in the list, and only if it is still what the cell
      // holds: an answer that arrives after more typing must not bring an old value back under Enter.
      const at = editor()?.value === highlight ? items.findIndex((item) => item.value === highlight) : -1;
      setLookup((l) => l && { ...l, items, index: at, loading: false, error: "" });
    } catch (err) {
      // A session that failed (connection lost…) is not reused: the next edit opens a new one.
      for (const [col, entry] of lookupCache) {
        if (await entry.session.catch(() => null) === session) {
          lookupCache.delete(col);
          session.close();
        }
      }
      if (seq === lookupSeq) setLookup((l) => l && { ...l, loading: false, error: err instanceof Error ? err.message : String(err) });
    }
  }

  // A new cell in the editor gets its own lookup; leaving the editor closes it.
  createEffect(
    on(
      () => {
        const current = editor();
        return current ? `${current.row}:${current.col}` : null;
      },
      (key, previous) => {
        if (key === previous) return;
        closeLookup();
        const current = editor();
        const col = current ? untrack(() => src(current.col)) : -1;
        if (current && props.columns[col]?.kind !== "bool") void openLookup(col, untrack(() => editor()?.value ?? ""));
      },
    ),
  );
  onCleanup(() => {
    closeLookup();
    dropLookups();
  });
  // Another table or a reload (columns and keys may have changed): sessions opened for the old one go.
  createEffect(on(() => props.resetKey, dropLookups, { defer: true }));

  /** Typing in a foreign-key cell searches the referenced table (a moment after the last key). */
  function lookupInput(text: string) {
    if (!lookup()) return;
    // What was typed is the value until a row is chosen again with ↑ / ↓.
    setLookup((l) => l && { ...l, index: -1 });
    window.clearTimeout(lookupTimer);
    const seq = lookupSeq;
    lookupTimer = window.setTimeout(() => void searchLookup(text, seq), 220);
  }

  /** ↑ / ↓ move through the list, Enter takes the highlighted row. True when the key was the list's. */
  function lookupKey(event: KeyboardEvent): boolean {
    const l = lookup();
    if (!l || !l.items.length) return false;
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      event.stopPropagation();
      const step = event.key === "ArrowDown" ? 1 : -1;
      setLookup({ ...l, index: Math.max(-1, Math.min(l.items.length - 1, l.index + step)) });
      root?.querySelector(".cell-lookup .on")?.scrollIntoView({ block: "nearest" });
      return true;
    }
    if (event.key === "Enter" && l.index >= 0) {
      event.preventDefault();
      event.stopPropagation();
      const current = editor();
      commitEditor(l.items[l.index].value, current ? { row: current.row + 1, col: current.col } : undefined);
      return true;
    }
    return false;
  }

  /** Keys inside a cell editor: Enter / Tab save and move, Esc cancels, Ctrl+Shift+N sets NULL. */
  function editorKey(event: KeyboardEvent, value: string | null, commitNow = false) {
    event.stopPropagation();
    const current = editor();
    if (!current) return;
    if (lookupKey(event)) return;
    if (commitNow) {
      event.preventDefault();
      commitEditor(value);
    } else if (event.key === "Enter") {
      event.preventDefault();
      commitEditor(value, { row: current.row + 1, col: current.col });
    } else if (event.key === "Tab") {
      event.preventDefault();
      commitEditor(value, { row: current.row, col: current.col + (event.shiftKey ? -1 : 1) });
    } else if (event.key === "Escape") {
      setEditor(null);
      root?.focus({ preventScroll: true });
    } else if ((event.ctrlKey || event.metaKey) && event.shiftKey && event.key.toLowerCase() === "n") {
      event.preventDefault();
      commitEditor(null);
    }
  }

  function commitEditor(value: string | null, move?: Pos) {
    const current = editor();
    if (!current) return;
    props.onEdit?.(ordered()[current.row], src(current.col), value);
    setEditor(null);
    root?.focus({ preventScroll: true });
    if (move) setCursor(move);
  }

  /** The selected rows (indexes in `props.rows`) in screen order: copies, deletion and the export take exactly these. */
  function selectedRows() {
    const s = sel();
    if (!s) return [] as number[];
    const rows: number[] = [];
    const order = ordered();
    for (const vr of rowList(s.rows)) {
      const source = order[vr];
      if (source !== undefined) rows.push(source);
    }
    return rows;
  }

  /** The query columns selected, in screen order: copies and SQL follow what is on screen. */
  function selectedCols() {
    const s = sel();
    if (!s) return [] as number[];
    const cols: number[] = [];
    for (let c = s.c1; c <= s.c2; c++) cols.push(src(c));
    return cols;
  }

  function formatSelection(format: CopyFormat) {
    const data = raw(props.rows);
    const rows = selectedRows().map((source) => data[source] ?? []);
    const cols = selectedCols();
    const names = cols.map((c) => props.columns[c].name);
    const val = (row: Cell[], c: number) => row[c];
    const text = (cell: Cell) => (isNullCell(cell) ? "" : cellText(cell));
    const literal = (cell: Cell, c: number) => (isNullCell(cell) ? "NULL" : sqlLiteral(cellText(cell), props.columns[c]?.kind ?? "text", props.dialect));
    const ident = (name: string) => quoteIdentFor(name, props.dialect);
    switch (format) {
      case "tsv":
        return rows.map((row) => cols.map((c) => text(val(row, c)).replace(/\t|\r?\n/g, " ")).join("\t")).join("\n");
      case "tsv-head":
        return [names.join("\t"), ...rows.map((row) => cols.map((c) => text(val(row, c)).replace(/\t|\r?\n/g, " ")).join("\t"))].join("\n");
      case "csv": {
        const esc = (value: string) => (/[",\n\r]/.test(value) ? `"${value.replace(/"/g, '""')}"` : value);
        return [names.map(esc).join(","), ...rows.map((row) => cols.map((c) => esc(text(val(row, c)))).join(","))].join("\n");
      }
      case "json": {
        const keys = uniqueNames(names);
        // MongoDB: nested documents and arrays go back as JSON (not as text), ids and dates in Extended JSON.
        const json = (row: Cell[], c: number) => (props.dialect === "mongo" ? documentValue(isNullCell(val(row, c)) ? null : cellText(val(row, c)), props.columns[c]?.typeName ?? "") : val(row, c) ?? null);
        return JSON.stringify(
          rows.map((row) => Object.fromEntries(cols.map((c, i) => [keys[i], json(row, c)]))),
          null,
          2,
        );
      }
      case "markdown": {
        const esc = (value: string) => value.replace(/\|/g, "\\|").replace(/\r?\n/g, " ");
        return [
          `| ${names.map(esc).join(" | ")} |`,
          `| ${cols.map((c) => (props.columns[c].kind === "number" ? "---:" : "---")).join(" | ")} |`,
          ...rows.map((row) => `| ${cols.map((c) => (isNullCell(val(row, c)) ? "NULL" : esc(text(val(row, c))))).join(" | ")} |`),
        ].join("\n");
      }
      case "xml":
        return resultToText({ columns: cols.map((c) => props.columns[c]), rows: rows.map((row) => cols.map((c) => val(row, c))), hasMore: false, rowsAffected: null }, "xml", props.tableName || "rows");
      case "insert": {
        const table = props.tableName || "tabla";
        const head = names.map(ident).join(", ");
        return rows.map((row) => `INSERT INTO ${table} (${head}) VALUES (${cols.map((c) => literal(val(row, c), c)).join(", ")});`).join("\n");
      }
      case "in": {
        const c = cols[0];
        const values = [...new Set(rows.map((row) => literal(val(row, c), c)))];
        return `(${values.join(", ")})`;
      }
      case "where":
        return rows
          .map((row) => `(${cols.map((c) => (isNullCell(val(row, c)) ? `${ident(props.columns[c].name)} IS NULL` : `${ident(props.columns[c].name)} = ${literal(val(row, c), c)}`)).join(" AND ")})`)
          .join("\n   OR ");
    }
  }

  function copy(format: CopyFormat = "tsv") {
    if (!sel()) return;
    const count = selectedRows().length;
    void copyText(formatSelection(format), `Copiado${count > 1 ? ` · ${count.toLocaleString()} filas` : ""}`);
  }

  /** «Exportar selección…»: the selected rows and columns, in screen order, to the owner's export. */
  function exportSelection() {
    if (!sel() || !props.onExportRows) return;
    const data = raw(props.rows);
    const cols = selectedCols();
    props.onExportRows({ columns: cols.map((c) => props.columns[c]), rows: selectedRows().map((source) => cols.map((c) => data[source]?.[c] ?? null)), gridColumns: props.columns.length });
  }

  function quickFilter(mode: "eq" | "ne" | "null" | "not-null" | "contains") {
    const f = focus();
    if (!f || !props.onFilter) return;
    const source = ordered()[f.row];
    const col = src(f.col);
    const cell = raw(props.rows)[source]?.[col];
    const isNull = isNullCell(cell);
    const op = isNull && mode === "eq" ? "null" : isNull && mode === "ne" ? "not-null" : mode;
    props.onFilter({ col, op, value: isNull ? "" : cellText(cell) });
  }
  function setNull() {
    const s = sel();
    if (!s || !props.editable || !props.onEdit) return;
    for (const source of selectedRows()) for (const c of selectedCols()) props.onEdit(source, c, null);
  }

  function contextMenu(event: MouseEvent) {
    const target = hit(event);
    if (target.type === "header" || target.type === "sort") {
      const col = src(target.col);
      openMenu(event, [
        { label: "Orden ascendente", icon: "asc", run: () => toggleSort(col, 1) },
        { label: "Orden descendente", icon: "desc", run: () => toggleSort(col, -1) },
        { label: "Quitar orden", disabled: !sort(), run: () => setSort(null) },
        ...(props.onColumnFilter ? [{ separator: true }, { label: "Filtrar esta columna…", icon: "filter", run: () => props.onColumnFilter?.(col) }] : []),
        { separator: true },
        { label: "Ajustar ancho", run: () => autofit(col) },
        { label: "Ajustar todas las columnas", run: () => autofit() },
        { label: "Restablecer orden de columnas", disabled: isIdentity(colOrder()), run: resetColumnOrder },
        { separator: true },
        { label: "Copiar nombre de columna", run: () => void copyText(props.columns[col].name) },
      ]);
      return;
    }
    if (target.type !== "cell" && target.type !== "gutter") return;
    const many = selectedRows().length;
    const items: MenuItem[] = [
      { label: "Copiar", keys: "Ctrl+C", icon: "copy", run: () => copy(state.settings.copyFormat) },
      { label: "Copiar con cabeceras", keys: "Ctrl+Shift+C", run: () => copy("tsv-head") },
      // The other formats in one submenu (#111); each copies exactly what its own entry did.
      {
        label: "Copiar como",
        submenu: [
          { label: "CSV", run: () => copy("csv") },
          { label: "JSON", run: () => copy("json") },
          { label: "Markdown", run: () => copy("markdown") },
          { label: "XML", run: () => copy("xml") },
          { separator: true },
          { label: "SQL INSERT", run: () => copy("insert") },
          { label: "Lista IN (…)", run: () => copy("in") },
          { label: "WHERE", run: () => copy("where") },
        ],
      },
      { separator: true },
      { label: "Ver valor", keys: "Mayús+Intro", icon: "eye", run: () => activate() },
    ];
    const history = props.rowHistory;
    if (history) {
      // The row under the pointer: the focus is only set once a click has selected something (not on the first right-click).
      const source = ordered()[target.row];
      const why = history.blocked ?? (source === undefined ? "Ninguna fila elegida" : (history.rowBlocked?.(source) ?? null));
      // Disabled with its reason, as greyed-out features are: the short part beside the label, all of it as the tooltip.
      items.push({ label: "Historial de la fila", icon: "history", disabled: Boolean(why), hint: why?.split(":")[0], title: why ?? undefined, run: () => source !== undefined && history.open(source) });
    }
    const f = focus();
    const fc = f ? src(f.col) : -1;
    if (f && props.onFollow && props.linkCols?.includes(fc)) {
      const source = ordered()[f.row];
      items.unshift(
        { label: `Ir a la fila referenciada${props.linkLabel ? ` (${props.linkLabel(fc)})` : ""}`, keys: "Ctrl+Clic", icon: "link", run: () => source !== undefined && props.onFollow?.(source, fc) },
        { separator: true },
      );
    }
    if (props.onFilter) {
      items.push(
        { separator: true },
        {
          label: "Filtrar",
          icon: "filter",
          submenu: [
            { label: "Por este valor", run: () => quickFilter("eq") },
            { label: "Excluir este valor", run: () => quickFilter("ne") },
            { label: "Contiene este texto", run: () => quickFilter("contains") },
            { separator: true },
            { label: "Es NULL", run: () => quickFilter("null") },
            { label: "No es NULL", run: () => quickFilter("not-null") },
          ],
        },
      );
    }
    if (props.editable) {
      items.push(
        { separator: true },
        { label: "Editar celda", keys: "F2", run: () => focus() && beginEdit(focus()!) },
        { label: "Poner a NULL", keys: "Ctrl+Mayús+N", run: setNull },
        { label: "Añadir fila", keys: "Alt+Insert", icon: "plus", run: () => props.onInsert?.() },
        { label: "Clonar fila", keys: "Ctrl+D", run: () => focus() && props.onClone?.(ordered()[focus()!.row]) },
        { label: many > 1 ? `Eliminar ${many} filas` : "Eliminar fila", keys: "Supr", icon: "trash", danger: true, run: () => props.onDelete?.(selectedRows()) },
      );
      // Undo pending changes: the cell under the cursor, or its whole row (edits, deletion or a new row).
      const at = focus();
      const source = at ? ordered()[at.row] : undefined;
      if (at && source !== undefined && props.onRevert) {
        const col = src(at.col);
        const cellEdited = props.edits?.[`${source}:${col}`] !== undefined;
        const rowEdited = Object.keys(props.edits ?? {}).some((key) => key.startsWith(`${source}:`));
        const rowDeleted = props.deleted?.includes(source) ?? false;
        const rowNew = props.insertStart !== undefined && source >= props.insertStart;
        if (cellEdited) items.push({ label: "Deshacer el cambio de la celda", icon: "undo", run: () => props.onRevert?.(source, col) });
        if (rowEdited || rowDeleted || rowNew) items.push({ label: rowNew ? "Quitar la fila nueva" : rowDeleted ? "Restaurar la fila" : "Deshacer los cambios de la fila", icon: "undo", run: () => props.onRevert?.(source, null) });
      }
    }
    items.push({ separator: true }, { label: "Ajustar todas las columnas", run: () => autofit() });
    if (!isIdentity(colOrder())) items.push({ label: "Restablecer orden de columnas", run: resetColumnOrder });
    if (props.onExport) items.push({ label: "Exportar…", icon: "download", run: () => props.onExport?.() });
    if (props.onExportRows && sel()) items.push({ label: many > 1 ? `Exportar selección (${many.toLocaleString()} filas)…` : "Exportar selección…", icon: props.onExport ? undefined : "download", run: exportSelection });
    openMenu(event, items);
  }

  /** The cell and its row, in screen order, for the inspector's value and record views. */
  function inspectAt(pos: Pos) {
    const source = ordered()[pos.row];
    const col = src(pos.col);
    const info = props.columns[col];
    if (source === undefined || !info) return null;
    const row = raw(props.rows)[source] ?? [];
    const order = colOrder();
    return {
      source,
      col,
      inspect: { column: info.name, typeName: info.typeName, value: row[col] ?? null },
      record: { columns: inOrder(props.columns, order), row: inOrder(row, order), index: source },
    };
  }

  /** Shift+Enter or a double click: the value and the row go to the inspector, which the owner opens. */
  function activate(pos = focus()) {
    if (!pos || !props.onActivate) return;
    const shown = inspectAt(pos);
    if (!shown) return;
    setState("inspect", shown.inspect);
    setState("record", shown.record);
    props.onActivate(shown.source, shown.col);
  }

  function nextMatch(step = 1) {
    const query = search()?.toLowerCase();
    if (!query) return;
    const rows = ordered();
    const cols = props.columns.length;
    const total = rows.length * cols;
    const f = focus() ?? { row: 0, col: -1 };
    let index = f.row * cols + f.col;
    const data = raw(props.rows);
    const order = colOrder();
    for (let i = 0; i < total; i++) {
      index = (index + step + total) % total;
      const vr = Math.floor(index / cols);
      const col = index % cols;
      const cell = data[rows[vr]]?.[order[col] ?? col];
      if (!isNullCell(cell) && cellText(cell).toLowerCase().includes(query)) {
        setCursor({ row: vr, col });
        return;
      }
    }
  }

  // ------------------------------------------------------------ keyboard

  function onKey(event: KeyboardEvent) {
    if (colMove()) {
      // Esc drops a column being moved where it was.
      if (event.key === "Escape") {
        event.preventDefault();
        headerPress = null;
        endMove();
      }
      return;
    }
    if (editor()) return;
    const ctrl = event.ctrlKey || event.metaKey;
    const f = focus();
    const page = Math.max(1, Math.floor(((scroller?.clientHeight ?? 300) - headH()) / rowH()) - 1);
    const lastRow = ordered().length - 1;
    const lastCol = props.columns.length - 1;
    const move = (pos: Pos) => {
      event.preventDefault();
      setCursor(pos, event.shiftKey);
    };
    const key = event.key;
    if (ctrl && key.toLowerCase() === "c") {
      event.preventDefault();
      // Ajustes › Resultados › Formato al copiar; Ctrl+Mayús+C always adds the headers.
      copy(event.shiftKey ? "tsv-head" : state.settings.copyFormat);
      return;
    }
    if (ctrl && key.toLowerCase() === "a") {
      event.preventDefault();
      selectAll();
      return;
    }
    if (ctrl && key === "Enter" && props.onSave) {
      event.preventDefault();
      props.onSave();
      return;
    }
    if (ctrl && key.toLowerCase() === "f") {
      event.preventDefault();
      event.stopPropagation();
      setSearch(search() ?? "");
      queueMicrotask(() => searchInput?.select());
      return;
    }
    if (key === "F3") {
      event.preventDefault();
      nextMatch(event.shiftKey ? -1 : 1);
      return;
    }
    // Only an editable grid takes it: elsewhere it is "Ventana nueva".
    if (ctrl && event.shiftKey && key.toLowerCase() === "n" && props.editable && props.onEdit) {
      event.preventDefault();
      setNull();
      return;
    }
    if (ctrl && key.toLowerCase() === "d" && props.editable && f) {
      event.preventDefault();
      props.onClone?.(ordered()[f.row]);
      return;
    }
    if (event.altKey && key === "Insert" && props.editable) {
      event.preventDefault();
      props.onInsert?.();
      return;
    }
    if (key === "Escape" && search() !== null) {
      setSearch(null);
      return;
    }
    // Esc goes back to the single selection: the active cell alone (a second Esc reaches whatever is around the grid).
    if (key === "Escape" && f) {
      const r = rect();
      if (picked() || (r && (r.r1 !== r.r2 || r.c1 !== r.c2))) {
        event.preventDefault();
        event.stopPropagation();
        setCursor(f);
        return;
      }
    }
    if (!f) {
      if (["ArrowDown", "ArrowUp", "ArrowLeft", "ArrowRight", "Home", "End", "PageDown", "PageUp", "Tab"].includes(key)) move({ row: 0, col: 0 });
      return;
    }
    switch (key) {
      case "ArrowDown":
        return move({ row: ctrl ? lastRow : f.row + 1, col: f.col });
      case "ArrowUp":
        return move({ row: ctrl ? 0 : f.row - 1, col: f.col });
      case "ArrowRight":
        return move({ row: f.row, col: ctrl ? lastCol : f.col + 1 });
      case "ArrowLeft":
        return move({ row: f.row, col: ctrl ? 0 : f.col - 1 });
      case "PageDown":
        return move({ row: f.row + page, col: f.col });
      case "PageUp":
        return move({ row: f.row - page, col: f.col });
      case "Home":
        return move(ctrl ? { row: 0, col: 0 } : { row: f.row, col: 0 });
      case "End":
        return move(ctrl ? { row: lastRow, col: lastCol } : { row: f.row, col: lastCol });
      case "Tab":
        // Past the last cell (or before the first) Tab leaves the grid: a keyboard user is never trapped in it.
        if (event.shiftKey ? f.row === 0 && f.col === 0 : f.row >= lastRow && f.col === lastCol) return;
        event.preventDefault();
        setCursor(event.shiftKey ? { row: f.col === 0 ? f.row - 1 : f.row, col: f.col === 0 ? lastCol : f.col - 1 } : { row: f.col === lastCol ? f.row + 1 : f.row, col: f.col === lastCol ? 0 : f.col + 1 });
        return;
      case "Enter":
        event.preventDefault();
        if (event.shiftKey || !props.editable) activate();
        else beginEdit(f);
        return;
      case "F2":
        event.preventDefault();
        beginEdit(f);
        return;
      case "Delete":
        if (props.onDelete && props.editable) {
          event.preventDefault();
          props.onDelete(selectedRows());
        }
        return;
    }
    if (props.editable && key.length === 1 && !ctrl && !event.altKey) {
      event.preventDefault();
      beginEdit(f, key);
    }
  }

  /** A block pasted into an editable grid: from the active cell, in screen order, past the last row as new rows. */
  function onPaste(event: ClipboardEvent) {
    if (!props.editable || !props.onPaste || editor()) return;
    const text = event.clipboardData?.getData("text/plain") ?? "";
    const at = focus();
    if (!text || !at) return;
    event.preventDefault();
    const block = parseCsv(text.replace(/\r?\n$/, ""), "\t");
    if (!block.length) return;
    const order = ordered();
    const cells: { row: number; col: number; value: string | null }[] = [];
    let extra = 0;
    for (let r = 0; r < block.length; r++) {
      const screenRow = at.row + r;
      const source = screenRow < order.length ? order[screenRow] : raw(props.rows).length + extra++;
      for (let c = 0; c < block[r].length; c++) {
        const screenCol = at.col + c;
        if (screenCol >= props.columns.length) break;
        const col = src(screenCol);
        cells.push({ row: source, col, value: pastedValue(block[r][c], props.columns[col]?.kind ?? "text") });
      }
    }
    props.onPaste(cells);
    // The pasted block stays selected.
    const width = Math.max(1, ...block.map((row) => row.length));
    setPicked(null);
    setAnchor(at);
    setFocus({ row: at.row + block.length - 1, col: Math.min(props.columns.length - 1, at.col + width - 1) });
  }

  // ------------------------------------------------------------ lifecycle

  onMount(() => {
    props.api?.({
      deleteSelected: () => {
        if (props.onDelete && props.editable && sel()) props.onDelete(selectedRows());
        root?.focus({ preventScroll: true });
      },
      focus: () => root?.focus({ preventScroll: true }),
    });
    refreshPalette();
    const ro = new ResizeObserver(() => {
      if (scroller) setViewport({ w: scroller.clientWidth, h: scroller.clientHeight });
      schedule();
    });
    if (scroller) ro.observe(scroller);
    const mo = new MutationObserver(() => {
      refreshPalette();
      schedule();
    });
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "style", "data-density"] });
    // A theme's font that was still loading when the grid measured: measure again once it is there.
    const fontsLoaded = () => {
      if (autoWidths.length) refitFont();
      schedule();
    };
    document.fonts?.addEventListener?.("loadingdone", fontsLoaded);
    onCleanup(() => document.fonts?.removeEventListener?.("loadingdone", fontsLoaded));
    const up = () => onMouseUp();
    window.addEventListener("mouseup", up);
    // Resizing or moving a column goes on outside the grid.
    const move = (event: MouseEvent) => {
      if (drag || headerPress) onMouseMove(event);
    };
    window.addEventListener("mousemove", move);
    onCleanup(() => {
      ro.disconnect();
      mo.disconnect();
      window.removeEventListener("mouseup", up);
      window.removeEventListener("mousemove", move);
      if (frame) cancelAnimationFrame(frame);
      if (edgeFrame) cancelAnimationFrame(edgeFrame);
    });
  });

  createEffect(
    on(
      () => [props.resetKey, props.columns] as const,
      ([key, columns], previous) => {
        // `on` runs on every notification, not only on a change: a console's next page replaces its result object, which
        // re-reads the same key and columns. That is more rows of the same result, so the selection and scroll stay.
        if (previous && previous[0] === key && previous[1] === columns) return;
        setLocalSort(null);
        setPicked(null);
        setAnchor(null);
        setFocus(null);
        setEditor(null);
        // A new result shows its columns in the query's order, like it gets its own widths.
        headerPress = null;
        if (colMove()) endMove();
        stopSlide();
        const start = untrack(() => props.initialColumnOrder?.());
        const names = props.columns.map((col) => col.name);
        const fits = start && start.names.length === names.length && start.names.every((name, i) => name === names[i]) && isPermutation(start.order, names.length);
        setColOrder(fits ? start.order : identityOrder(props.columns.length));
        if (scroller) {
          scroller.scrollTop = 0;
          scroller.scrollLeft = 0;
        }
        setScroll({ x: 0, y: 0 });
        refreshPalette();
        measureAll();
      },
    ),
  );

  // A filtered view of the same result: the old selection points at other rows, so it goes; the rest stays.
  createEffect(
    on(
      () => props.rowsKey,
      () => {
        setPicked(null);
        setAnchor(null);
        setFocus(null);
        setEditor(null);
        if (scroller) scroller.scrollTop = 0;
        setScroll((current) => ({ ...current, y: 0 }));
      },
      { defer: true },
    ),
  );

  // Picked rows are screen positions: another order puts other rows there, so a sort ends them (the cell clicked last
  // stays selected), as a filter or a new result does. More rows (loading the next page) keep them; fewer rows (new
  // rows taken out) end them too: the rows after the ones that went move up into the picked positions.
  createEffect(
    on(
      sort,
      () => {
        if (!picked()) return;
        setPicked(null);
        setAnchor(focus());
      },
      { defer: true },
    ),
  );
  let shownRows = 0;
  createEffect(
    on(ordered, (order) => {
      const shrank = order.length < shownRows;
      shownRows = order.length;
      if (!shrank || !picked()) return;
      setPicked(null);
      setAnchor(focus());
    }),
  );

  createEffect(() => {
    props.rows;
    props.rows.length;
    props.deleted?.length;
    props.edits && Object.keys(props.edits).length;
    props.hasMore;
    props.loading;
    props.linkCols;
    ordered();
    scroll();
    viewport();
    shownWidths();
    colOrder();
    colMove();
    anchor();
    focus();
    picked();
    sort();
    hoverCol();
    search();
    state.settings.zebra;
    state.settings.density;
    state.settings.nullText;
    state.settings.dateFormat;
    state.settings.numberFormat;
    state.settings.maxCellChars;
    schedule();
  });

  // Selection statistics for the status bar. Only this grid's own are cleared: another tab's grid may have written since.
  const clearStats = () => untrack(() => state.gridStats && state.gridStats.owner === props.busyKey && setState("gridStats", null));
  // Worked out in slices between frames (a column of 100k rows is a quarter of a million cells: one go froze the
  // window for half a second when a header was pressed or dropped) and not at all while a column is being dragged.
  let statsRun = 0;
  createEffect(() => {
    const s = sel();
    const run = ++statsRun;
    if (!s || (rowCount(s.rows) === 1 && s.c1 === s.c2)) {
      clearStats();
      return;
    }
    if (colMove()) return;
    const rows = ordered();
    const order = colOrder();
    const data = raw(props.rows);
    const owner = untrack(() => props.busyKey);
    let cells = 0;
    let numeric = 0;
    let sum = 0;
    let min: number | null = null;
    let max: number | null = null;
    const distinct = new Set<string>();
    const budget = 250_000;
    const sliceMs = 4; // a slice never holds the main thread for more than a frame's slack, whatever the cell types
    // Only the selected rows (picked ones need not be next to each other): range by range, row by row.
    const ranges = s.rows;
    let ri = 0;
    let vr = ranges[0]?.[0] ?? 0;
    let seen = 0;
    const next = () => {
      if (++vr > ranges[ri][1] && ++ri < ranges.length) vr = ranges[ri][0];
    };
    const step = () => {
      if (run !== statsRun) return;
      const deadline = performance.now() + sliceMs;
      for (; ri < ranges.length; next()) {
        if (cells > budget) {
          ri = ranges.length;
          break;
        }
        if ((++seen & 255) === 0 && performance.now() > deadline) break;
        const row = data[rows[vr]];
        for (let c = s.c1; c <= s.c2; c++) {
          cells++;
          const sc = order[c] ?? c;
          const cell = row?.[sc];
          if (isNullCell(cell)) continue;
          if (distinct.size < 10_000) distinct.add(cellText(cell));
          const n = typeof cell === "number" ? cell : props.columns[sc]?.kind === "number" ? Number(cell) : NaN;
          if (!Number.isNaN(n) && Number.isFinite(n)) {
            numeric++;
            sum += n;
            min = min === null ? n : Math.min(min, n);
            max = max === null ? n : Math.max(max, n);
          }
        }
      }
      if (ri < ranges.length) {
        timer = window.setTimeout(step, 0);
        return;
      }
      setState("gridStats", { cells, rows: rowCount(ranges), numeric, sum, min, max, distinct: distinct.size, owner } as GridStats);
    };
    let timer = window.setTimeout(step, 0);
    onCleanup(() => window.clearTimeout(timer));
  });

  createEffect(() => {
    const f = focus();
    if (!f) return;
    if (state.inspectorOpen && (state.inspectorMode === "value" || state.inspectorMode === "record")) {
      const shown = inspectAt(f);
      if (!shown) return;
      setState("inspect", shown.inspect);
      setState("record", shown.record);
    }
  });

  // The owner hears of the order (the export follows it); a grid that goes away takes its order with it.
  createEffect(
    on(colOrder, (order) => {
      const report = props.onColumnOrder;
      if (!report) return;
      report(isIdentity(order) ? null : { names: untrack(() => props.columns.map((col) => col.name)), order: [...order] });
    }),
  );
  onCleanup(() => props.onColumnOrder?.(null));

  onCleanup(clearStats);

  const editorBox = () => {
    const current = editor();
    if (!current) return null;
    const xs = colX();
    return {
      left: xs[current.col] - scroll().x,
      top: headH() + current.row * rowH() - scroll().y,
      width: shownWidths()[current.col],
      height: rowH(),
    };
  };

  return (
    <div class="grid" ref={root} tabIndex={0} data-focus-default onKeyDown={onKey} onContextMenu={contextMenu} onPaste={onPaste}>
      <canvas ref={canvas} class="grid-canvas" />
      <div
        class="grid-scroll"
        ref={scroller}
        onScroll={(event) => {
          const el = event.currentTarget;
          setScroll({ x: el.scrollLeft, y: el.scrollTop });
          if (props.hasMore && !props.loading && el.scrollTop + el.clientHeight > el.scrollHeight - rowH() * 8) props.onNeedMore?.();
        }}
        onMouseDown={onMouseDown}
        onMouseMove={onMouseMove}
        onMouseLeave={onLeave}
        onDblClick={onDoubleClick}
      >
        <div class="grid-sizer" data-row-h={rowH()} style={{ width: `${contentW()}px`, height: `${contentH()}px` }} />
      </div>
      <Show when={editorBox()}>
        {(box) => (
          <div class="cell-editor" style={{ left: `${box().left}px`, top: `${box().top}px`, width: `${Math.max(box().width, editorDate() ? 190 : 160)}px`, height: `${box().height}px` }}>
            <Show
              when={props.columns[src(editor()!.col)]?.kind === "bool"}
              fallback={
                <>
                  <input
                    value={editor()!.value}
                    spellcheck={false}
                    role={lookup() ? "combobox" : undefined}
                    aria-autocomplete={lookup() ? "list" : undefined}
                    aria-expanded={lookup() ? true : undefined}
                    aria-controls={lookup() ? "cell-lookup" : undefined}
                    aria-activedescendant={lookup() && lookup()!.index >= 0 ? `cell-lookup-${lookup()!.index}` : undefined}
                    onInput={(event) => {
                      setEditor({ ...editor()!, value: event.currentTarget.value });
                      lookupInput(event.currentTarget.value);
                    }}
                    onKeyDown={(event) => editorKey(event, editor()!.value)}
                    onBlur={(event) => {
                      // The calendar button keeps the editor open.
                      if (event.relatedTarget instanceof Element && event.relatedTarget.closest(".cell-editor")) return;
                      if (editor()) commitEditor(editor()!.value);
                    }}
                  />
                  <Show when={editorDate()}>
                    <label class="cell-date" title="Elegir en el calendario">
                      <CalendarDays size={13} />
                      <input
                        type="date"
                        tabIndex={-1}
                        value={/^\d{4}-\d{2}-\d{2}/.exec(editor()!.value)?.[0] ?? ""}
                        onClick={(event) => {
                          try {
                            event.currentTarget.showPicker();
                          } catch {
                            /* the picker opens on click anyway */
                          }
                        }}
                        onChange={(event) => {
                          const date = event.currentTarget.value;
                          if (!date || !editor()) return;
                          setEditor({ ...editor()!, value: withDate(editor()!.value, date) });
                          root?.querySelector<HTMLInputElement>(".cell-editor input:not([type=date])")?.focus();
                        }}
                        onKeyDown={(event) => editorKey(event, editor()!.value)}
                        onBlur={(event) => {
                          if (event.relatedTarget instanceof Element && event.relatedTarget.closest(".cell-editor")) return;
                          if (editor()) commitEditor(editor()!.value);
                        }}
                      />
                    </label>
                  </Show>
                </>
              }
            >
              <div class="cell-bool" tabIndex={0} role="radiogroup" aria-label={`Valor: ${editor()!.value || "NULL"} (t, f o espacio para cambiarlo)`} onKeyDown={(event) => {
                const current = editor()!;
                // Plain letters only: Ctrl+S, Ctrl+Shift+N… keep their meaning.
                const plain = !event.ctrlKey && !event.metaKey && !event.altKey;
                if (plain && /^[t1sy]$/i.test(event.key)) return editorKey(event, "true", true);
                if (plain && /^[f0n]$/i.test(event.key)) return editorKey(event, "false", true);
                if (event.key === " " || event.key === "ArrowLeft" || event.key === "ArrowRight") {
                  event.preventDefault();
                  event.stopPropagation();
                  setEditor({ ...current, value: current.value === "true" ? "false" : "true" });
                  return;
                }
                editorKey(event, current.value === "" ? null : current.value);
              }} onBlur={(event) => {
                if (event.relatedTarget instanceof Element && event.relatedTarget.closest(".cell-editor")) return;
                if (editor()) commitEditor(editor()!.value === "" ? null : editor()!.value);
              }}>
                <For each={["true", "false"]}>
                  {(value) => (
                    <button type="button" role="radio" tabIndex={-1} aria-checked={editor()!.value === value} classList={{ on: editor()!.value === value }} onMouseDown={(event) => { event.preventDefault(); commitEditor(value); }}>
                      {value}
                    </button>
                  )}
                </For>
              </div>
            </Show>
            <button type="button" title="Poner a NULL (Ctrl+Mayús+N)" onMouseDown={(event) => { event.preventDefault(); commitEditor(null); }}>NULL</button>
          </div>
        )}
      </Show>
      <Show when={editorBox() && lookup()}>
        {(l) => {
          const LIST_H = 236;
          const place = () => {
            const box = editorBox()!;
            const below = box.top + box.height + LIST_H < (root?.clientHeight ?? Infinity);
            return { left: `${Math.max(0, box.left)}px`, top: `${below ? box.top + box.height + 2 : box.top - LIST_H - 2}px`, width: `${Math.max(box.width, 280)}px` };
          };
          return (
            <div class="cell-lookup" id="cell-lookup" style={place()} role="listbox" aria-label="Valores de la tabla referenciada" onMouseDown={(event) => event.preventDefault()}>
              <div class="cell-lookup-head">
                <span>{l().title || "Tabla referenciada"}</span>
                <Show when={l().loading}><span class="muted">buscando…</span></Show>
              </div>
              <Show when={l().error}><div class="cell-lookup-note error">{l().error}</div></Show>
              <Show when={!l().loading && !l().error && !l().items.length}><div class="cell-lookup-note">Ninguna fila coincide.</div></Show>
              <div class="cell-lookup-list" role="presentation">
                <For each={l().items}>
                  {(item, i) => (
                    <button
                      type="button"
                      role="option"
                      id={`cell-lookup-${i()}`}
                      tabIndex={-1}
                      aria-selected={l().index === i()}
                      classList={{ on: l().index === i() }}
                      onClick={() => {
                        const current = editor();
                        commitEditor(item.value, current ? { row: current.row + 1, col: current.col } : undefined);
                      }}
                    >
                      <code>{item.value}</code>
                      <span>{item.label}</span>
                    </button>
                  )}
                </For>
              </div>
            </div>
          );
        }}
      </Show>
      <Show when={search() !== null}>
        <div class="grid-search">
          <input
            ref={searchInput}
            placeholder="Buscar en resultados"
            value={search() ?? ""}
            onInput={(event) => setSearch(event.currentTarget.value)}
            onKeyDown={(event) => {
              event.stopPropagation();
              if (event.key === "Enter") nextMatch(event.shiftKey ? -1 : 1);
              if (event.key === "Escape") {
                setSearch(null);
                root?.focus();
              }
            }}
          />
          <button type="button" title="Anterior (Mayús+F3)" onClick={() => nextMatch(-1)}>↑</button>
          <button type="button" title="Siguiente (F3)" onClick={() => nextMatch(1)}>↓</button>
          <button type="button" title="Cerrar (Esc)" onClick={() => setSearch(null)}>✕</button>
        </div>
      </Show>
      <Show when={!props.rows.length && !props.loading}>
        <div class="grid-empty">
          {/* An empty result: Gib wonders where the rows went (a picture, the grid stays clickable through it). */}
          <Show when={gibShows("empty")}><Gib size={56} mood="think" still /></Show>
          <span>Sin filas</span>
        </div>
      </Show>
      <Show when={props.busyKey}>{(key) => <BusyOverlay tabId={key()} />}</Show>
    </div>
  );
}

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value));
}

/** A boolean cell as true / false, or null (NULL or something that is not a boolean). */
function boolOf(cell: Cell | undefined): boolean | null {
  if (cell === undefined || isNullCell(cell)) return null;
  const text = cellText(cell).trim().toLowerCase();
  if (/^(true|t|1|yes|y|sí|si)$/.test(text)) return true;
  if (/^(false|f|0|no|n)$/.test(text)) return false;
  return null;
}

/** "2024-03-15 10:20:30+02" with its date part replaced (time and zone kept), or just the date. */
export function withDate(value: string, date: string): string {
  const match = /^\s*\d{4}-\d{2}-\d{2}(.*)$/s.exec(value);
  return match ? `${date}${match[1]}` : date;
}
