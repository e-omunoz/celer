// MongoDB on the interface side, as pure functions (dev/mongo-check.ts tests them): the connection URI, the console's
// completion words and templates, and the statements the table viewer and the document editor send. The core
// (src-tauri/src/mongo.rs) parses mongosh-style statements and never runs JavaScript, so everything here writes
// object literals / relaxed Extended JSON only.

/** A `mongodb://` or `mongodb+srv://` connection string. */
export function isMongoUri(text: string | undefined): boolean {
  return /^mongodb(\+srv)?:\/\//i.test((text ?? "").trim());
}

const URI_CREDENTIALS = /^(mongodb(?:\+srv)?:\/\/)([^@/?#]*)@/i;

/** The password written in the URI (`mongodb://user:pass@…`), decoded; null without one. */
export function mongoUriPassword(uri: string): string | null {
  const m = URI_CREDENTIALS.exec(uri.trim());
  if (!m) return null;
  const colon = m[2].indexOf(":");
  if (colon < 0) return null;
  try {
    return decodeURIComponent(m[2].slice(colon + 1));
  } catch {
    return m[2].slice(colon + 1);
  }
}

/** The URI without its password (the user stays): the password goes to the credential store instead. */
export function withoutMongoUriPassword(uri: string): string {
  return uri.trim().replace(URI_CREDENTIALS, (_all, scheme: string, cred: string) => {
    const colon = cred.indexOf(":");
    return `${scheme}${colon < 0 ? cred : cred.slice(0, colon)}@`;
  });
}

/** Host, port and database read from a single-host URI, to label the connection ("app@db1"). */
export function mongoUriSummary(uri: string): { host: string; database: string } {
  const m = /^mongodb(?:\+srv)?:\/\/(?:[^@/?#]*@)?([^/?#]*)(?:\/([^?#]*))?/i.exec(uri.trim());
  return { host: m?.[1]?.split(",")[0] ?? "", database: decodeURIComponent(m?.[2] ?? "") };
}

// ---------------------------------------------------------------- names and values

/** A collection as the console addresses it: `db.name`, or `db.getCollection("…")` when the name is not an identifier. */
export function collectionRef(name: string, database?: string): string {
  const coll = /^[A-Za-z_$][\w$]*$/.test(name) && !/^(getCollection|getSiblingDB|getName|runCommand|adminCommand|aggregate|stats|version)$/.test(name) ? `.${name}` : `.getCollection(${JSON.stringify(name)})`;
  return database ? `db.getSiblingDB(${JSON.stringify(database)})${coll}` : `db${coll}`;
}

/** A field name as an object-literal key: bare when it is an identifier, quoted otherwise. */
export function fieldKey(name: string): string {
  return /^[A-Za-z_$][\w$]*$/.test(name) ? name : JSON.stringify(name);
}

const NUMERIC_TYPES = new Set(["int", "long", "double", "decimal"]);

/**
 * A grid value written back as a literal of its BSON type (`typeName` from the core): ObjectId("…") for ids,
 * ISODate for dates, numbers bare, nested documents and arrays as their JSON, the rest as a JSON string.
 */
export function mongoLiteral(value: string | null, typeName: string): string {
  if (value === null) return "null";
  const t = typeName.toLowerCase();
  if (t === "objectid" && /^[0-9a-f]{24}$/i.test(value)) return `ObjectId("${value}")`;
  if (t === "date" && /^\d{4}-\d{2}-\d{2}/.test(value)) return `ISODate(${JSON.stringify(value.replace(" ", "T") + (/[zZ]|[+-]\d\d:?\d\d$/.test(value) ? "" : "Z"))})`;
  if (t === "bool" && /^(true|false)$/i.test(value)) return value.toLowerCase();
  if (t === "long" && /^-?\d+$/.test(value)) return `NumberLong("${value}")`;
  if (t === "decimal" && /^-?\d+(\.\d+)?([eE][+-]?\d+)?$/.test(value)) return `NumberDecimal("${value}")`;
  if (NUMERIC_TYPES.has(t) && value.trim() !== "" && Number.isFinite(Number(value))) return String(Number(value));
  if ((t === "object" || t === "array") && isJson(value)) return value;
  return JSON.stringify(value);
}

/** A value the user typed in a cell, for a column of `typeName`: numbers, true/false, null, JSON and ObjectId kept as such. */
export function typedLiteral(text: string, typeName: string): string {
  const s = text.trim();
  if (/^(ObjectId|ISODate|NumberLong|NumberInt|NumberDecimal|UUID|new Date)\s*\(/.test(s)) return s;
  if (s === "null") return "null";
  const t = typeName.toLowerCase();
  if (t === "string") return JSON.stringify(text);
  if (t === "mixed" || t === "null" || t === "") {
    if (/^(true|false)$/.test(s) || (s !== "" && Number.isFinite(Number(s)))) return s;
    if (/^[[{]/.test(s) && isJson(s)) return s;
    return JSON.stringify(text);
  }
  return mongoLiteral(text, t);
}

function isJson(text: string): boolean {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

/** The `_id` filter of a row: `{ _id: ObjectId("…") }` or `{ _id: <literal> }`. */
export function idFilter(id: string | null, typeName: string): string {
  return `{ _id: ${mongoLiteral(id, typeName)} }`;
}

export interface MongoColumn {
  name: string;
  typeName: string;
}

/** A row of the grid as a document literal (top-level fields; nested ones from their JSON). Nulls of absent fields are left out. */
export function rowDocument(columns: MongoColumn[], row: (string | null)[], options: { withId?: boolean; skipNull?: boolean } = {}): string {
  const parts: string[] = [];
  columns.forEach((col, i) => {
    if (col.name === "_id" && options.withId === false) return;
    const value = row[i] ?? null;
    if (value === null && options.skipNull) return;
    parts.push(`${fieldKey(col.name)}: ${mongoLiteral(value, col.typeName)}`);
  });
  return `{ ${parts.join(", ")} }`;
}

/** A row as pretty JSON for the «Documento» view and «Copiar como JSON» (nested values parsed back, ids in Extended JSON). */
export function rowJson(columns: MongoColumn[], row: (string | null)[], skipNull = true): string {
  const doc: Record<string, unknown> = {};
  columns.forEach((col, i) => {
    const value = row[i] ?? null;
    if (value === null && skipNull && col.name !== "_id") return;
    doc[col.name] = documentValue(value, col.typeName);
  });
  return JSON.stringify(doc, null, 2);
}

/** A grid value as a JSON value of the document: nested JSON parsed, ids, dates and 64-bit numbers in Extended JSON. */
export function documentValue(value: string | null, typeName: string): unknown {
  if (value === null) return null;
  const t = typeName.toLowerCase();
  if (t === "objectid" && /^[0-9a-f]{24}$/i.test(value)) return { $oid: value };
  if (t === "date") return { $date: value.replace(" ", "T") + "Z" };
  if (t === "bool") return value === "true";
  if ((t === "int" || t === "double") && Number.isFinite(Number(value))) return Number(value);
  if (t === "long") return { $numberLong: value };
  if (t === "decimal") return { $numberDecimal: value };
  if (t === "object" || t === "array" || t === "mixed") {
    try {
      return JSON.parse(value);
    } catch {
      return value;
    }
  }
  return value;
}

/** Pretty-prints compact JSON from a cell; null when it is not JSON. */
export function prettyJson(text: string): string | null {
  const s = text.trim();
  if (!/^[[{]/.test(s)) return null;
  try {
    return JSON.stringify(JSON.parse(s), null, 2);
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------- table viewer

/** A filter/sort text the viewer accepts: empty, or one balanced `{…}` (no JavaScript: the core refuses functions anyway). */
export function checkObjectText(text: string): string | null {
  const s = text.trim();
  if (!s) return null;
  if (!s.startsWith("{") || !s.endsWith("}")) return "Escribe un documento entre llaves, p. ej. { estado: \"A\" }";
  let depth = 0;
  let quote = "";
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (quote) {
      if (c === "\\") i++;
      else if (c === quote) quote = "";
      continue;
    }
    if (c === '"' || c === "'") quote = c;
    else if (c === "{" || c === "[") depth++;
    else if (c === "}" || c === "]") {
      depth--;
      if (depth < 0) return "Llaves sin abrir.";
      if (depth === 0 && i < s.length - 1) return "Sobra texto después de la llave de cierre.";
    }
  }
  if (quote) return "Falta cerrar unas comillas.";
  if (depth !== 0) return "Faltan llaves de cierre.";
  if (/\bfunction\b|=>|\$where\b|\$function\b|\$accumulator\b/.test(s)) return "No se admite JavaScript en el filtro.";
  return null;
}

/** A column filter of the table viewer (state.ts ColumnFilter), as the parts this module needs. */
export interface MongoColumnFilter {
  col: string;
  op: string;
  value: string;
  value2: string;
  values: string[];
  enabled: boolean;
}

const escapeRegex = (text: string) => text.replace(/[.*+?^${}()|[\]\\/]/g, "\\$&");

/** One column filter as a MongoDB condition (`campo: { $gt: 5 }`); null when it says nothing. */
export function filterPart(filter: MongoColumnFilter, typeName: string): string | null {
  const key = fieldKey(filter.col);
  const lit = (value: string) => typedLiteral(value, typeName);
  const re = (pattern: string) => `{ $regex: ${JSON.stringify(pattern)}, $options: "i" }`;
  switch (filter.op) {
    case "eq": return `${key}: ${lit(filter.value)}`;
    case "ne": return `${key}: { $ne: ${lit(filter.value)} }`;
    case "gt": return `${key}: { $gt: ${lit(filter.value)} }`;
    case "gte": return `${key}: { $gte: ${lit(filter.value)} }`;
    case "lt": return `${key}: { $lt: ${lit(filter.value)} }`;
    case "lte": return `${key}: { $lte: ${lit(filter.value)} }`;
    case "contains": return `${key}: ${re(escapeRegex(filter.value))}`;
    case "not-contains": return `${key}: { $not: ${re(escapeRegex(filter.value))} }`;
    case "starts": return `${key}: ${re(`^${escapeRegex(filter.value)}`)}`;
    case "ends": return `${key}: ${re(`${escapeRegex(filter.value)}$`)}`;
    case "null": return `${key}: null`;
    case "not-null": return `${key}: { $ne: null }`;
    case "empty": return `${key}: { $in: [null, ""] }`;
    case "between": return `${key}: { $gte: ${lit(filter.value)}, $lte: ${lit(filter.value2)} }`;
    case "in":
    case "not-in": {
      if (!filter.values.length) return null;
      const list = filter.values.map((value) => (value === "\u0000NULL" ? "null" : lit(value)));
      return `${key}: { ${filter.op === "in" ? "$in" : "$nin"}: [${list.join(", ")}] }`;
    }
  }
  return null;
}

/** The viewer's filter: its own `{…}` text and its enabled column filters, joined with $and when there are several. */
export function viewFilter(where: string, filters: MongoColumnFilter[], columns: MongoColumn[]): string {
  const parts = filters
    .filter((f) => f.enabled)
    .map((f) => filterPart(f, columns.find((c) => c.name === f.col)?.typeName ?? ""))
    .filter((part): part is string => Boolean(part))
    .map((part) => `{ ${part} }`);
  const own = where.trim();
  if (own && own !== "{}") parts.unshift(own);
  if (!parts.length) return "{}";
  return parts.length === 1 ? parts[0] : `{ $and: [${parts.join(", ")}] }`;
}

/** The find the table viewer runs on `ref` (the collection as the core qualifies it: `db.coll`…). */
export function viewFind(ref: string, filter: string, sort: string): string {
  let out = `${ref}.find(${filter.trim() || "{}"})`;
  if (sort.trim() && sort.trim() !== "{}") out += `.sort(${sort.trim()})`;
  return out;
}

/** The count that goes with the viewer's filter. */
export function viewCount(ref: string, filter: string): string {
  return `${ref}.countDocuments(${filter.trim() || "{}"})`;
}

/** Sort document for a grid column click. */
export function sortFor(field: string, desc: boolean): string {
  return `{ ${fieldKey(field)}: ${desc ? -1 : 1} }`;
}

/** What the change builder needs from a table tab (state.ts TableTab). */
export interface MongoChanges {
  qualified: string;
  gridCols: MongoColumn[];
  rows: (string | number | boolean | null)[][];
  edits: Record<string, string | null>;
  deleted: number[];
  inserts: (string | null)[][];
}

const cellString = (value: string | number | boolean | null | undefined): string | null => (value === null || value === undefined ? null : String(value));

/**
 * The pending changes of a collection tab as statements by `_id`: deleteOne, updateOne with $set, then insertOne of the new documents (empty fields left out, `_id` generated when empty).
 */
export function mongoChangeStatements(tab: MongoChanges): string[] {
  const idIndex = tab.gridCols.findIndex((c) => c.name === "_id");
  const idType = tab.gridCols[idIndex]?.typeName ?? "objectId";
  const idOf = (row: number) => idFilter(cellString(tab.rows[row]?.[idIndex]), idType);
  const lines: string[] = [];
  for (const row of tab.deleted) lines.push(`${tab.qualified}.deleteOne(${idOf(row)})`);
  const byRow = new Map<number, number[]>();
  for (const key of Object.keys(tab.edits)) {
    const [r, c] = key.split(":").map(Number);
    if (tab.deleted.includes(r)) continue;
    byRow.set(r, [...(byRow.get(r) ?? []), c]);
  }
  for (const [row, cols] of byRow) {
    const set: string[] = [];
    for (const col of cols) {
      const meta = tab.gridCols[col];
      if (!meta || meta.name === "_id") continue;
      set.push(`${fieldKey(meta.name)}: ${typedLiteral(tab.edits[`${row}:${col}`] ?? "null", meta.typeName)}`);
    }
    if (set.length) lines.push(`${tab.qualified}.updateOne(${idOf(row)}, { $set: { ${set.join(", ")} } })`);
  }
  for (const insert of tab.inserts) {
    const parts = tab.gridCols
      .map((col, i) => ({ col, value: insert[i] }))
      .filter(({ value }) => value !== null && value !== "")
      .map(({ col, value }) => `${fieldKey(col.name)}: ${col.name === "_id" && /^[0-9a-f]{24}$/i.test(value!) ? `ObjectId("${value}")` : typedLiteral(value!, col.typeName)}`);
    lines.push(`${tab.qualified}.insertOne({ ${parts.join(", ")} })`);
  }
  return lines;
}

/** insertMany in chunks for the importer: each element is a JSON object (Extended JSON allowed). */
export function insertManyStatements(ref: string, docs: string[], chunk = 500): string[] {
  const out: string[] = [];
  for (let i = 0; i < docs.length; i += chunk) out.push(`${ref}.insertMany([${docs.slice(i, i + chunk).join(", ")}])`);
  return out;
}

// ---------------------------------------------------------------- console: completion and templates

/** Collection methods, with a short Spanish hint for the completion list. */
export const COLLECTION_METHODS: [string, string][] = [
  ["find", "Busca documentos: find(filtro, proyección)"],
  ["findOne", "El primer documento que cumple el filtro"],
  ["aggregate", "Pipeline de agregación: aggregate([{ $match: … }, …])"],
  ["countDocuments", "Cuenta los documentos que cumplen el filtro"],
  ["estimatedDocumentCount", "Recuento aproximado (metadatos)"],
  ["distinct", "Valores distintos de un campo"],
  ["getIndexes", "Índices de la colección"],
  ["insertOne", "Inserta un documento"],
  ["insertMany", "Inserta varios documentos"],
  ["updateOne", "Modifica el primer documento que cumple el filtro"],
  ["updateMany", "Modifica todos los que cumplen el filtro"],
  ["replaceOne", "Sustituye un documento"],
  ["deleteOne", "Borra el primer documento que cumple el filtro"],
  ["deleteMany", "Borra todos los que cumplen el filtro"],
  ["createIndex", "Crea un índice"],
  ["createIndexes", "Crea varios índices"],
  ["dropIndex", "Borra un índice"],
  ["dropIndexes", "Borra índices"],
  ["drop", "Borra la colección"],
  ["renameCollection", "Renombra la colección"],
];

/** Cursor methods after find(). */
export const CURSOR_METHODS: [string, string][] = [
  ["sort", "Orden: sort({ campo: 1 })"],
  ["limit", "Máximo de documentos"],
  ["skip", "Salta documentos"],
  ["projection", "Campos a devolver"],
  ["hint", "Índice a usar"],
  ["collation", "Intercalación"],
  ["maxTimeMS", "Tiempo máximo en el servidor"],
  ["count", "Cuenta lo que devolvería"],
];

/** Database methods after `db.`. */
export const DB_METHODS: [string, string][] = [
  ["getCollection", "Una colección por su nombre"],
  ["getCollectionNames", "Nombres de las colecciones"],
  ["getCollectionInfos", "Colecciones con sus opciones"],
  ["getSiblingDB", "Otra base de datos"],
  ["aggregate", "Agregación de base de datos ($currentOp…)"],
  ["runCommand", "Comando del servidor"],
  ["adminCommand", "Comando sobre admin"],
  ["createCollection", "Crea una colección"],
  ["createView", "Crea una vista"],
  ["dropDatabase", "Borra la base de datos"],
  ["stats", "Estadísticas de la base de datos"],
  ["getName", "Nombre de la base de datos"],
  ["version", "Versión del servidor"],
];

/** Query operators: inside a filter (find, countDocuments, deleteMany, the first argument of an update, $match). */
export const QUERY_OPERATORS: string[] = [
  "$eq", "$ne", "$gt", "$gte", "$lt", "$lte", "$in", "$nin", "$and", "$or", "$nor", "$not", "$exists", "$type", "$regex", "$options",
  "$elemMatch", "$size", "$all", "$expr", "$text", "$search", "$mod", "$where",
];
/** Update operators: the top level of an update document. */
export const UPDATE_OPERATORS: string[] = [
  "$set", "$unset", "$inc", "$mul", "$rename", "$min", "$max", "$push", "$pull", "$addToSet", "$pop", "$currentDate", "$setOnInsert", "$each",
];
/** Aggregation stages: the top level of each element of a pipeline. */
export const STAGES: string[] = [
  "$match", "$group", "$project", "$sort", "$limit", "$skip", "$unwind", "$lookup", "$addFields", "$set", "$unset", "$count", "$facet", "$bucket",
  "$sortByCount", "$replaceRoot", "$sample", "$out", "$merge", "$unionWith", "$densify", "$fill",
];
/** Accumulators and expressions: inside a stage ($group, $project…) and inside $expr. */
export const EXPRESSION_OPERATORS: string[] = [
  "$sum", "$avg", "$min", "$max", "$first", "$last", "$push", "$addToSet", "$count", "$concat", "$toUpper", "$toLower", "$dateToString", "$year", "$month",
  "$dayOfMonth", "$cond", "$ifNull", "$size", "$arrayElemAt", "$filter", "$map", "$toString", "$toInt", "$round",
  "$eq", "$ne", "$gt", "$gte", "$lt", "$lte", "$in", "$and", "$or", "$not",
];
/** Every operator, where the cursor's place says nothing. */
export const OPERATORS: string[] = [...new Set([...QUERY_OPERATORS, ...UPDATE_OPERATORS, ...STAGES, ...EXPRESSION_OPERATORS])];

const FILTER_METHODS = new Set(["find", "findOne", "countDocuments", "deleteOne", "deleteMany", "findOneAndDelete", "distinct", "watch"]);
const UPDATE_METHODS = new Set(["updateOne", "updateMany", "findOneAndUpdate", "replaceOne", "findOneAndReplace"]);

/**
 * The `$` operators that fit where the cursor is, from the call it is in: query operators in a filter, update
 * operators at the top of an update, stages at the top of a pipeline element, expressions inside a stage or $expr.
 */
export function operatorsAt(before: string): string[] {
  // Open brackets with, for "(", the method called and how many arguments were passed before the cursor's.
  const stack: { ch: string; method?: string; arg: number; key?: string }[] = [];
  let quote = "";
  for (let i = 0; i < before.length; i++) {
    const c = before[i];
    if (quote) {
      if (c === "\\") i++;
      else if (c === quote) quote = "";
      continue;
    }
    if (c === '"' || c === "'") quote = c;
    else if (c === "(") stack.push({ ch: c, method: /([A-Za-z_$][\w$]*)\s*$/.exec(before.slice(0, i))?.[1], arg: 0 });
    else if (c === "{" || c === "[") stack.push({ ch: c, arg: 0, key: /(\$[\w]+)\s*:\s*$/.exec(before.slice(0, i))?.[1] });
    else if (c === ")" || c === "}" || c === "]") stack.pop();
    else if (c === "," && stack.length) stack[stack.length - 1].arg++;
  }
  // Inside $expr, aggregation expressions.
  if (stack.some((b) => b.key === "$expr")) return EXPRESSION_OPERATORS;
  const call = stack.map((b, i) => ({ b, i })).reverse().find(({ b }) => b.ch === "(");
  if (!call) return OPERATORS;
  const inner = stack.slice(call.i + 1);
  const method = call.b.method ?? "";
  if (method === "aggregate") {
    // [ { $stage: … } ]: depth 2 is the top of a stage; $match keeps query operators, others take expressions.
    const top = inner[0]?.ch === "[" ? 2 : 1;
    if (inner.length <= top) return STAGES;
    return inner[top]?.key === "$match" ? QUERY_OPERATORS : EXPRESSION_OPERATORS;
  }
  if (UPDATE_METHODS.has(method) && call.b.arg === 1) {
    if (inner[0]?.ch === "[") return inner.length <= 2 ? STAGES : EXPRESSION_OPERATORS;
    return inner.length <= 1 ? UPDATE_OPERATORS : QUERY_OPERATORS;
  }
  if (FILTER_METHODS.has(method) || UPDATE_METHODS.has(method)) return QUERY_OPERATORS;
  return OPERATORS;
}

/** Constructors the core understands in arguments. */
export const CONSTRUCTORS: string[] = ["ObjectId", "ISODate", "NumberLong", "NumberInt", "NumberDecimal", "UUID", "Timestamp", "BinData"];

/** Console templates (the «Plantillas» menu on a MongoDB connection). `$coll` is replaced with the collection. */
export const MONGO_TEMPLATES: { label: string; body: string }[] = [
  { label: "Buscar con filtro y orden", body: "db.$coll.find({ campo: \"valor\" }).sort({ _id: -1 }).limit(50)" },
  { label: "Contar documentos", body: "db.$coll.countDocuments({})" },
  { label: "Valores distintos", body: "db.$coll.distinct(\"campo\")" },
  { label: "Agrupar y contar", body: "db.$coll.aggregate([\n  { $match: {} },\n  { $group: { _id: \"$campo\", total: { $sum: 1 } } },\n  { $sort: { total: -1 } }\n])" },
  { label: "Unir con otra colección ($lookup)", body: "db.$coll.aggregate([\n  { $lookup: { from: \"otra\", localField: \"campo\", foreignField: \"_id\", as: \"rel\" } },\n  { $limit: 20 }\n])" },
  { label: "Desplegar un array ($unwind)", body: "db.$coll.aggregate([\n  { $unwind: \"$array\" },\n  { $limit: 50 }\n])" },
  { label: "Insertar un documento", body: "db.$coll.insertOne({ nombre: \"…\", creado: new Date() })" },
  { label: "Modificar por _id", body: "db.$coll.updateOne({ _id: ObjectId(\"…\") }, { $set: { campo: \"valor\" } })" },
  { label: "Borrar por _id", body: "db.$coll.deleteOne({ _id: ObjectId(\"…\") })" },
  { label: "Crear índice", body: "db.$coll.createIndex({ campo: 1 }, { name: \"ix_campo\" })" },
  { label: "Índices de la colección", body: "db.$coll.getIndexes()" },
  { label: "Estadísticas de la base", body: "db.stats()" },
];

export function templateFor(body: string, collection: string): string {
  return body.replace(/db\.\$coll/g, collectionRef(collection || "coleccion"));
}

/**
 * What to complete at the cursor of a MongoDB console: `db.` → collections and db methods; `db.coll.` → collection
 * methods; `).` → cursor methods; `$` → operators (and `"$field` paths); inside an object → the collection's fields.
 */
export function mongoCompletionContext(before: string): { kind: "db" | "collection" | "cursor" | "operator" | "fieldPath" | "field" | "none"; collection?: string; word: string } {
  const word = /[\w$]*$/.exec(before)?.[0] ?? "";
  const head = before.slice(0, before.length - word.length);
  if (word.startsWith("$") && /["']$/.test(head)) return { kind: "fieldPath", word: word.replace(/^\$/, ""), collection: lastCollection(before) };
  if (word.startsWith("$")) return { kind: "operator", word };
  if (/\bdb\.$/.test(head)) return { kind: "db", word };
  const coll = /\bdb\.(?:getCollection\(\s*["']([^"']+)["']\s*\)|([A-Za-z_$][\w$]*))\.$/.exec(head);
  if (coll) return { kind: "collection", collection: coll[1] ?? coll[2], word };
  if (/\)\s*\.$/.test(head)) return { kind: "cursor", word };
  if (/[{,]\s*$/.test(head) && openBraces(before) > 0) return { kind: "field", collection: lastCollection(before), word };
  return { kind: "none", word };
}

function lastCollection(text: string): string | undefined {
  const all = [...text.matchAll(/\bdb\.(?:getCollection\(\s*["']([^"']+)["']\s*\)|([A-Za-z_$][\w$]*))\s*\./g)];
  const last = all[all.length - 1];
  const name = last?.[1] ?? last?.[2];
  return name && !DB_METHODS.some(([m]) => m === name) ? name : undefined;
}

function openBraces(text: string): number {
  let depth = 0;
  let quote = "";
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (quote) {
      if (c === "\\") i++;
      else if (c === quote) quote = "";
    } else if (c === '"' || c === "'") quote = c;
    else if (c === "{") depth++;
    else if (c === "}") depth--;
  }
  return depth;
}

/** Guidance the AI assistant gets for a MongoDB connection. */
export const MONGO_AI_HINT =
  "La conexión es MongoDB. Escribe sentencias al estilo mongosh, una por línea: db.coleccion.find({...}).sort({...}).limit(n), " +
  "db.coleccion.aggregate([...]), countDocuments, distinct, insertOne/insertMany, updateOne/updateMany con $set, deleteOne/deleteMany, " +
  "createIndex. Los argumentos son literales de objeto o Extended JSON: ObjectId(\"…\"), ISODate(\"…\"), NumberLong, /regex/i. " +
  "No uses JavaScript (ni variables, ni funciones, ni bucles, ni $where): Celer no ejecuta JavaScript. No hay SQL ni transacciones.";

/** replaceOne of a whole document edited as JSON in the «Documento» view. */
export function replaceStatement(ref: string, id: string | null, idType: string, doc: string): string {
  return `${ref}.replaceOne(${idFilter(id, idType)}, ${doc})`;
}
