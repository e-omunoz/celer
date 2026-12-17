import { createStore } from "solid-js/store";
import { api, errorText } from "./api";
import { gib, kindOf, notify, reloadTable, reloadTableSafe, state as appState, tableDirty } from "./state";
import type { DbKind, ExecOutput, ObjectRef, TableColumn } from "./types";
import { effectiveDialect, nonTransactionalEngine, tableEngineSql } from "./testDataSql";
import {
  blankRow,
  cellDisplay,
  columnLetters,
  columnSpans,
  detectDelimiter,
  detectHeader,
  importBatch,
  importFormat,
  importStatements,
  parseCellRange,
  parseCsv,
  parseJsonRows,
  pastedCells,
  type ImportFormat,
  type SheetCell,
} from "./importFormats";

export { detectDelimiter, importFormat, parseCsv, parseJsonRows, type ImportFormat };

/** Rows asked of the core at a time while a sheet is imported (the sheet itself stays there). */
const SHEET_CHUNK = 5_000;
/** Data rows shown as examples in the mapping. */
const PREVIEW = 200;

export interface ImportState {
  open: boolean;
  connId: string;
  obj: ObjectRef | null;
  qualified: string;
  columns: TableColumn[];
  quoted: string[];
  fileName: string;
  /** The file's full path (to read another sheet of the same workbook). */
  filePath: string;
  format: ImportFormat;
  /** JSON as cells (CSV is parsed from `text`). */
  grid: string[][];
  /** JSON objects: the header comes from their keys, always. */
  keyedHeader: boolean;
  sheets: string[];
  sheet: string;
  text: string;
  delimiter: string;
  hasHeader: boolean;
  emptyAsNull: boolean;
  /** For each table column, the source column index that feeds it (-1 = not imported). */
  mapping: number[];
  running: boolean;
  done: number;
  total: number;
  // ---- a sheet (or a pasted block), read by position: rows and columns are sheet positions (0 = row 1 / column A)
  /** The open sheet in the core (0: none; a pasted block lives in `pasted`). */
  handle: number;
  /** Its used area. */
  area: { r1: number; c1: number; r2: number; c2: number };
  /** The first rows of the used area, typed (for the header choice). */
  head: SheetCell[][];
  /** The range typed by the user ("": the used area). */
  range: string;
  /** Header row (sheet position), -1: none. */
  headerRow: number;
  /** The header row found when the sheet was opened (-1: none), to label it «detectada». */
  detectedHeader: number;
  /** First data row when there is no header and no range (a title above the data is skipped). */
  autoStart: number;
  /** For the first rows of the used area: the columns with data from each one down (see `columnSpans`). */
  spans: ([number, number] | null)[];
  /** The header cells and the first data rows of the import area, typed. */
  headerCells: SheetCell[];
  previewRows: SheetCell[][];
  /** A pasted block, whole (it is small: it came through the clipboard). */
  pasted: SheetCell[][];
  /** A workbook being read: rows so far and in all (0: not known yet). */
  reading: { rows: number; total: number } | null;
  /** The table's storage engine when it takes no transactions (MySQL MyISAM, MariaDB Aria…): rows stay on a failure. */
  nonTransactional: string;
}

const NO_AREA = { r1: 0, c1: 0, r2: -1, c2: -1 };

export const [importer, setImporter] = createStore<ImportState>({
  open: false,
  connId: "",
  obj: null,
  qualified: "",
  columns: [],
  quoted: [],
  fileName: "",
  filePath: "",
  format: "csv",
  grid: [],
  keyedHeader: false,
  sheets: [],
  sheet: "",
  text: "",
  delimiter: ",",
  hasHeader: true,
  emptyAsNull: true,
  mapping: [],
  running: false,
  done: 0,
  total: 0,
  handle: 0,
  area: NO_AREA,
  head: [],
  range: "",
  headerRow: -1,
  detectedHeader: -1,
  autoStart: 0,
  spans: [],
  headerCells: [],
  previewRows: [],
  pasted: [],
  reading: null,
  nonTransactional: "",
});

let cancelRequested = false;
let openSeq = 0;

/** A file is loaded (CSV text, JSON cells, a sheet or a pasted block). */
export function hasFile() {
  return Boolean(importer.fileName);
}

/** Read by position (a workbook's sheet or a block pasted from Excel). */
export const isSheetLike = () => importer.format === "sheet" || importer.format === "paste";

/**
 * The area the user chose (a range), within the used area; null when the range does not parse. Without a range,
 * the used area from the header row (or the first data row) down: a title above the table neither adds rows nor
 * columns (a title in A1 over a table in B3:G7 imports B..G).
 */
export function importArea(): { r1: number; c1: number; r2: number; c2: number } | null {
  const used = importer.area;
  if (!importer.range.trim()) {
    const top = importer.headerRow >= 0 ? importer.headerRow : importer.detectedHeader >= 0 ? importer.detectedHeader : importer.autoStart;
    const span = importer.spans[top - used.r1];
    return span ? { r1: Math.max(used.r1, top), c1: span[0], r2: used.r2, c2: span[1] } : used;
  }
  const r = parseCellRange(importer.range);
  if (!r) return null;
  return { r1: r.r1, c1: r.c1, r2: Math.min(r.r2 ?? used.r2, used.r2), c2: Math.min(r.c2 ?? used.c2, used.c2) };
}

/** First data row of a sheet: after the header, from the range's top (or the data found, without a range). */
function dataStart(area: { r1: number }) {
  // Without a header the detected header row is data (autoStart is the row after it); title rows above stay skipped.
  const start = importer.headerRow < 0 && importer.detectedHeader >= 0 ? importer.detectedHeader : importer.autoStart;
  const top = importer.range.trim() ? area.r1 : Math.max(area.r1, start);
  return importer.headerRow >= 0 ? Math.max(importer.headerRow + 1, top) : top;
}

/** Rows that will be imported (a sheet's are counted by position; blank lines in it are skipped when importing). */
export function importRowCount(): number {
  if (!hasFile()) return 0;
  if (isSheetLike()) {
    const area = importArea();
    return area ? Math.max(0, area.r2 - dataStart(area) + 1) : 0;
  }
  return parsed().rows.length;
}

export function parsed() {
  if (!hasFile()) return { header: [] as string[], rows: [] as string[][] };
  if (isSheetLike()) {
    const area = importArea();
    if (!area) return { header: [] as string[], rows: [] as string[][] };
    const width = Math.max(0, area.c2 - area.c1 + 1);
    const header = Array.from({ length: width }, (_, i) => cellDisplay(importer.headerCells[i] ?? null).trim() || `columna ${columnLetters(area.c1 + i)}`);
    return { header, rows: importer.previewRows.map((row) => row.map(cellDisplay)) };
  }
  const all = importer.format === "csv" ? parseCsv(importer.text, importer.delimiter) : importer.grid;
  if (!importer.hasHeader && !importer.keyedHeader) return { header: (all[0] ?? []).map((_, index) => `columna ${index + 1}`), rows: all };
  return { header: all[0] ?? [], rows: all.slice(1) };
}

function autoMap(header: string[], columns: TableColumn[]) {
  const norm = (value: string) => value.toLowerCase().replace(/[^a-z0-9]/g, "");
  return columns.map((col) => header.findIndex((name) => norm(name) === norm(col.name)));
}

/** Lets go of the sheet kept in the core for this wizard. */
function releaseSheet() {
  if (importer.handle) void api().sheetClose(importer.handle).catch(() => {});
}

export async function startImport(connId: string, obj: ObjectRef) {
  try {
    const opened = await api().openSession(connId, appState.passwords[connId]);
    try {
      if (obj.database) await api().useDatabase(opened.sessionId, obj.database).catch(() => {});
      const [columns, info] = await Promise.all([api().tableColumns(opened.sessionId, obj), api().objectSql(opened.sessionId, obj)]);
      const quoted = await api().quoteIdents(opened.sessionId, columns.map((col) => col.name));
      // MyISAM, Aria…: a failure or Detener leaves the rows already written (said before and after).
      let nonTransactional = "";
      if (effectiveDialect(kindOf(connId), opened.serverInfo) === "mysql") {
        const out = await api().execute(opened.sessionId, tableEngineSql({ database: obj.database || opened.database, schema: obj.schema, name: obj.name }), 10).catch(() => null);
        nonTransactional = nonTransactionalEngine(out?.results.find((r) => r.columns.length)?.rows ?? null);
      }
      // MongoDB sessions have no transactions: each insertMany stays even if a later one fails.
      if (kindOf(connId) === "mongo") nonTransactional = "MongoDB";
      releaseSheet();
      setImporter({ open: true, connId, obj, qualified: info.qualified, columns, quoted, nonTransactional, fileName: "", filePath: "", format: "csv", grid: [], keyedHeader: false, sheets: [], sheet: "", text: "", mapping: columns.map(() => -1), running: false, done: 0, total: 0, ...emptySheet() });
    } finally {
      void api().closeSession(opened.sessionId).catch(() => {});
    }
  } catch (err) {
    notify(errorText(err), "error");
  }
}

const emptySheet = () => ({ handle: 0, area: NO_AREA, head: [] as SheetCell[][], range: "", headerRow: -1, detectedHeader: -1, autoStart: 0, spans: [] as ([number, number] | null)[], headerCells: [] as SheetCell[], previewRows: [] as SheetCell[][], pasted: [] as SheetCell[][], reading: null });

export async function pickImportFile() {
  const path = await api().pickOpenPath([
    { name: "Datos (CSV, JSON, Excel, OpenDocument)", extensions: ["csv", "tsv", "txt", "json", "jsonl", "ndjson", "xlsx", "xlsm", "xlsb", "xls", "ods"] },
    { name: "CSV / TSV", extensions: ["csv", "tsv", "txt"] },
    { name: "JSON", extensions: ["json", "jsonl", "ndjson"] },
    { name: "Hojas de cálculo", extensions: ["xlsx", "xlsm", "xlsb", "xls", "ods"] },
  ]);
  if (!path) return;
  try {
    const fileName = path.split(/[\\/]/).pop() ?? path;
    const format = importFormat(path);
    if (format === "sheet") {
      await openSheet(path, null, fileName);
      return;
    }
    releaseSheet();
    if (format === "json") {
      const { text } = await api().readTextFile(path);
      const json = parseJsonRows(text);
      setImporter({ fileName, filePath: path, format, grid: json.rows, sheets: [], sheet: "", keyedHeader: json.objects, hasHeader: true, text: "", ...emptySheet() });
    } else {
      const { text } = await api().readTextFile(path);
      const delimiter = path.toLowerCase().endsWith(".tsv") ? "\t" : detectDelimiter(text);
      setImporter({ fileName, filePath: path, format, grid: [], sheets: [], sheet: "", keyedHeader: false, text, delimiter, ...emptySheet() });
    }
    remap();
  } catch (err) {
    notify(errorText(err), "error");
  }
}

/**
 * Reads a sheet of a workbook in the core (with progress, and «Cancelar» stops it): the wizard gets its first
 * rows, typed, finds the header row and where the data starts, and maps the columns.
 */
async function openSheet(path: string, sheet: string | null, fileName = importer.fileName) {
  const seq = ++openSeq;
  const openId = `sheet-${Date.now()}-${seq}`;
  setImporter("reading", { rows: 0, total: 0 });
  const stopListening = await api()
    .onSheetProgress((p) => p.openId === openId && seq === openSeq && setImporter("reading", { rows: p.rows, total: p.total }))
    .catch(() => () => {});
  readingId = openId;
  try {
    const info = await api().sheetOpen(path, sheet, openId);
    if (seq !== openSeq) {
      void api().sheetClose(info.handle).catch(() => {});
      return;
    }
    releaseSheet();
    const found = detectHeader(info.preview);
    const area = info.rows ? { r1: info.firstRow, c1: info.firstCol, r2: info.firstRow + info.rows - 1, c2: info.lastCol } : NO_AREA;
    setImporter({
      fileName,
      filePath: path,
      format: "sheet",
      grid: [],
      text: "",
      keyedHeader: false,
      sheets: info.sheets,
      sheet: info.sheet,
      handle: info.handle,
      area,
      head: info.preview.slice(0, 30),
      range: "",
      headerRow: found.header >= 0 ? info.firstRow + found.header : -1,
      detectedHeader: found.header >= 0 ? info.firstRow + found.header : -1,
      autoStart: info.firstRow + found.start,
      spans: info.spans ?? [],
      pasted: [],
      reading: null,
    });
    await refreshPreview(info.preview, info.firstRow);
    remap();
  } catch (err) {
    if (seq === openSeq) {
      setImporter("reading", null);
      if (!/cancelada/i.test(errorText(err))) notify(errorText(err), "error");
    }
  } finally {
    stopListening();
    if (readingId === openId) readingId = "";
  }
}

let readingId = "";

/** Another sheet of the workbook. */
export async function pickSheet(sheet: string) {
  await openSheet(importer.filePath, sheet);
}

/**
 * The header cells and first data rows of the area to import, from the rows at hand (`known`, starting at sheet
 * row `knownFrom`) or asked of the core.
 */
async function refreshPreview(known: SheetCell[][] = importer.format === "paste" ? importer.pasted : [], knownFrom = 0) {
  const area = importArea();
  if (!area || area.r2 < 0) {
    setImporter({ headerCells: [], previewRows: [] });
    return;
  }
  const start = dataStart(area);
  const last = Math.min(area.r2, start + PREVIEW - 1);
  const slice = (row: SheetCell[]) => Array.from({ length: area.c2 - area.c1 + 1 }, (_, i) => row[area.c1 + i - importer.area.c1] ?? null);
  const fromKnown = (r: number) => (r >= knownFrom && r - knownFrom < known.length ? known[r - knownFrom] : undefined);
  const header = importer.headerRow >= 0 ? fromKnown(importer.headerRow) : undefined;
  const rows: SheetCell[][] = [];
  let complete = true;
  for (let r = start; r <= last; r++) {
    const row = fromKnown(r);
    if (!row) {
      complete = false;
      break;
    }
    rows.push(slice(row));
  }
  if (complete && (header || importer.headerRow < 0)) {
    setImporter({ headerCells: header ? slice(header) : [], previewRows: rows });
    return;
  }
  if (!importer.handle) return;
  try {
    const [head, data] = await Promise.all([
      importer.headerRow >= 0 ? api().sheetRows(importer.handle, importer.headerRow, importer.headerRow, area.c1, area.c2) : Promise.resolve([] as SheetCell[][]),
      last >= start ? api().sheetRows(importer.handle, start, last, area.c1, area.c2) : Promise.resolve([] as SheetCell[][]),
    ]);
    setImporter({ headerCells: head[0] ?? [], previewRows: data });
  } catch (err) {
    notify(errorText(err), "error");
  }
}

/** A range typed in the wizard ("" for the whole used area): the header and examples follow it. */
export async function setImportRange(text: string) {
  setImporter("range", text.trim().toUpperCase());
  const area = importArea();
  if (!area) return;
  // A header above the new range stays only if it is right above it; otherwise the range's first row may be it.
  if (text.trim() && importer.headerRow >= 0 && (importer.headerRow < area.r1 - 1 || importer.headerRow > area.r2)) setImporter("headerRow", area.r1);
  await refreshPreview(importer.format === "paste" ? importer.pasted : importer.head, importer.format === "paste" ? 0 : importer.area.r1);
  remap();
}

/** The header row (sheet position), or -1 for none. */
export async function setHeaderRow(row: number) {
  setImporter("headerRow", row);
  await refreshPreview(importer.format === "paste" ? importer.pasted : importer.head, importer.format === "paste" ? 0 : importer.area.r1);
  remap();
}

/** Rows offered as the header: the first non-empty rows of the used area (or of the range). */
export function headerChoices(): { row: number; label: string }[] {
  const source = importer.format === "paste" ? importer.pasted : importer.head;
  const from = importer.format === "paste" ? 0 : importer.area.r1;
  const out: { row: number; label: string }[] = [];
  source.slice(0, 30).forEach((row, i) => {
    const texts = row.map(cellDisplay).filter((text) => text.trim());
    if (texts.length) out.push({ row: from + i, label: `Fila ${from + i + 1}: ${texts.slice(0, 4).join(", ")}${texts.length > 4 ? "…" : ""}` });
  });
  return out;
}

/**
 * A block pasted from Excel (or any tab-separated text): read like a sheet, with its header found and its values
 * typed, then mapped as a file would be.
 */
export async function pasteImport(text: string) {
  if (importer.running || !text.trim()) return;
  const cells = pastedCells(text);
  if (!cells.length) return;
  releaseSheet();
  openSeq++;
  const found = detectHeader(cells);
  const width = Math.max(0, ...cells.map((row) => row.length));
  setImporter({
    fileName: "Pegado del portapapeles",
    filePath: "",
    format: "paste",
    grid: [],
    text: "",
    keyedHeader: false,
    sheets: [],
    sheet: "",
    ...emptySheet(),
    pasted: cells,
    head: cells.slice(0, 30),
    area: { r1: 0, c1: 0, r2: cells.length - 1, c2: width - 1 },
    headerRow: found.header,
    detectedHeader: found.header,
    autoStart: found.start,
    spans: columnSpans(cells, 30),
  });
  await refreshPreview(cells, 0);
  remap();
}

export function remap() {
  setImporter("mapping", autoMap(parsed().header, importer.columns));
}

/** The INSERT statements for `rows` with the wizard's table and mapping. */
export function importSql(rows: SheetCell[][], dialect: DbKind): string[] {
  return importStatements(rows, { qualified: importer.qualified, columns: importer.columns, quoted: importer.quoted, mapping: importer.mapping, emptyAsNull: importer.emptyAsNull }, dialect);
}

/**
 * The rows to import, a batch at a time: a sheet's come from the core in chunks (it is never all in the window
 * as text), the rest from what was read.
 */
async function* importChunks(): AsyncGenerator<{ rows: SheetCell[][]; span: number }> {
  if (importer.format === "sheet" || importer.format === "paste") {
    const area = importArea();
    if (!area) return;
    const mapping = importer.mapping.slice();
    for (let start = dataStart(area); start <= area.r2; start += SHEET_CHUNK) {
      const end = Math.min(area.r2, start + SHEET_CHUNK - 1);
      const rows =
        importer.format === "paste"
          ? importer.pasted.slice(start, end + 1).map((row) => row.slice(area.c1, area.c2 + 1))
          : await api().sheetRows(importer.handle, start, end, area.c1, area.c2);
      // `span`: the sheet rows this chunk covers (the progress), blank lines included.
      yield { rows: rows.filter((row) => !blankRow(row, mapping)), span: end - start + 1 };
    }
    return;
  }
  const rows = parsed().rows;
  yield { rows, span: rows.length };
}

/** The session could not be opened: nothing was tried (as opposed to a failure inside the transaction). */
export class SessionOpenError extends Error {}

/**
 * Runs `work` on a session of its own, in one transaction: the import's inserts and the test data generator's. A
 * console's open transaction is never mixed in (it is another session). Commits when `work` ends; any failure, or a
 * Cancelar that throws from `work`, rolls everything back and is thrown again. `onSession` gets the session (to cancel
 * a statement that is running).
 */
export async function insertInTransaction(connId: string, database: string | undefined, work: (exec: (sql: string) => Promise<ExecOutput>) => Promise<void>, onSession?: (sessionId: string | null) => void): Promise<void> {
  const opened = await api()
    .openSession(connId, appState.passwords[connId])
    .catch((err) => {
      throw new SessionOpenError(errorText(err));
    });
  const session = opened.sessionId;
  onSession?.(session);
  try {
    if (database) await api().useDatabase(session, database).catch(() => {});
    await api().setAutocommit(session, false);
    await work((sql) => api().execute(session, sql, 1));
    await api().commit(session);
  } catch (err) {
    await api().rollback(session).catch(() => {});
    throw err;
  } finally {
    onSession?.(null);
    void api().closeSession(session).catch(() => {});
  }
}

/**
 * Reloads the open tabs of a table (after rows went in). A tab with unsaved edits, deletions or new rows is left as it
 * is (reloading would throw them away): a notice says so and offers the reload, which asks first as F5 does.
 */
export function reloadTableTabs(connId: string, name: string | undefined) {
  for (const tab of appState.tabs) {
    if (tab.kind !== "table" || tab.connId !== connId || tab.obj.name !== name) continue;
    if (!tableDirty(tab)) {
      void reloadTable(tab.id);
      continue;
    }
    const tabId = tab.id;
    notify(`La pestaña ${tab.title} no se recargó: tiene cambios sin guardar`, "warning", "Guarda o descarta los cambios y recárgala (F5) para ver las filas nuevas.", {
      label: "Recargar",
      run: () => void reloadTableSafe(tabId),
    });
  }
}

/** Imports every row in one transaction; any failure rolls the whole import back. */
export async function runImport() {
  const total = importRowCount();
  if (!total || !importer.mapping.some((value) => value >= 0)) return;
  const dialect = kindOf(importer.connId);
  cancelRequested = false;
  setImporter({ running: true, done: 0, total });
  const batch = importBatch(dialect);
  let imported = 0;
  let covered = 0;
  try {
    await insertInTransaction(importer.connId, importer.obj?.database, async (exec) => {
      for await (const { rows, span } of importChunks()) {
        if (cancelRequested) throw new Error("Importación cancelada");
        const statements = importSql(rows, dialect);
        for (let i = 0; i < statements.length; i++) {
          if (cancelRequested) throw new Error("Importación cancelada");
          try {
            await exec(statements[i]);
          } catch (err) {
            throw new Error(`Filas ${imported + i * batch + 1}–${imported + Math.min(rows.length, (i + 1) * batch)}: ${errorText(err)}`);
          }
          const part = rows.length ? Math.min(rows.length, (i + 1) * batch) / rows.length : 1;
          setImporter("done", Math.min(total, covered + Math.round(span * part)));
        }
        imported += rows.length;
        covered += span;
        setImporter("done", Math.min(total, covered));
      }
    });
    const mongo = kindOf(importer.connId) === "mongo";
    notify(`${mongo ? "Importados" : "Importadas"} ${imported.toLocaleString()} ${mongo ? "documentos" : "filas"} en ${importer.obj?.name}`, "success");
    gib("saved");
    releaseSheet();
    setImporter({ open: false, running: false, handle: 0 });
    reloadTableTabs(importer.connId, importer.obj?.name);
  } catch (err) {
    setImporter("running", false);
    if (err instanceof SessionOpenError) notify(err.message, "error");
    else if (importer.nonTransactional) {
      const kept = `${kindOf(importer.connId) === "mongo" ? (importer.done ? `Al menos ${importer.done.toLocaleString()} documentos ya importados se quedan` : "Puede que algún documento se haya quedado") : importer.done ? `Al menos ${importer.done.toLocaleString()} filas ya importadas se quedan` : "Puede que alguna fila se haya quedado"} en ${importer.obj?.name}: ${importer.nonTransactional} no admite transacciones.`;
      notify(cancelRequested ? "Importación detenida" : "La importación falló a medias", cancelRequested ? "warning" : "error", cancelRequested ? kept : `${kept} ${errorText(err)}`);
      reloadTableTabs(importer.connId, importer.obj?.name);
    } else notify("No se importó nada: la operación se deshizo", "error", errorText(err));
  }
}

export function cancelImport() {
  if (importer.running) cancelRequested = true;
  else if (importer.reading) {
    // Stop reading the workbook; the wizard stays as it was before.
    if (readingId) void api().sheetCancel(readingId).catch(() => {});
    openSeq++;
    setImporter("reading", null);
  } else {
    releaseSheet();
    setImporter({ open: false, handle: 0 });
  }
}
