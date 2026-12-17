// The MongoDB console in CodeMirror: a small JavaScript-like highlighter (strings, numbers, comments, /regex/,
// $operators, constructors) and the completion of db., collections, methods, operators and sampled fields. No
// JavaScript package is needed: statements are mongosh-style and never run as JavaScript.
import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { StreamLanguage, type StringStream } from "@codemirror/language";
import { COLLECTION_METHODS, CONSTRUCTORS, CURSOR_METHODS, DB_METHODS, mongoCompletionContext, OPERATORS } from "./mongo";
import type { CompletionTable } from "./types";

const KEYWORDS = new Set(["db", "use", "show", "new", "true", "false", "null", "undefined"]);
const CTORS = new Set([...CONSTRUCTORS, "Date"]);

interface MongoState {
  inComment: boolean;
  /** The last significant character, to tell a /regex/ from a division. */
  last: string;
}

function token(stream: StringStream, state: MongoState): string | null {
  if (state.inComment) {
    if (stream.skipTo("*/")) {
      stream.match("*/");
      state.inComment = false;
    } else stream.skipToEnd();
    return "comment";
  }
  if (stream.eatSpace()) return null;
  if (stream.match("//")) {
    stream.skipToEnd();
    return "comment";
  }
  if (stream.match("/*")) {
    state.inComment = true;
    return "comment";
  }
  const ch = stream.peek()!;
  if (ch === '"' || ch === "'" || ch === "`") {
    stream.next();
    let escaped = false;
    for (let c = stream.next(); c !== undefined; c = stream.next()) {
      if (c === ch && !escaped) break;
      escaped = !escaped && c === "\\";
    }
    state.last = ch;
    return "string";
  }
  if (ch === "/" && "(,:[{=".includes(state.last)) {
    if (stream.match(/^\/(?:\\.|\[[^\]]*\]|[^/\\\n])+\/[gimsuy]*/)) {
      state.last = "/";
      return "string.special";
    }
  }
  if (stream.match(/^-?(?:0x[0-9a-f]+|\d+(?:\.\d+)?(?:e[+-]?\d+)?)/i)) {
    state.last = "0";
    return "number";
  }
  if (stream.match(/^\$[\w$.]*/)) {
    state.last = "$";
    return "keyword";
  }
  if (stream.match(/^[A-Za-z_][\w]*/)) {
    const word = stream.current();
    state.last = "a";
    if (KEYWORDS.has(word)) return word === "true" || word === "false" ? "bool" : word === "null" || word === "undefined" ? "null" : "keyword";
    if (CTORS.has(word)) return "typeName";
    if (stream.match(/^\s*:/, false)) return "propertyName";
    if (stream.match(/^\s*\(/, false)) return "variableName.function";
    return "variableName";
  }
  stream.next();
  state.last = ch;
  return /[{}[\]()]/.test(ch) ? "bracket" : /[.,;:]/.test(ch) ? "punctuation" : "operator";
}

export const mongoLanguage = StreamLanguage.define<MongoState>({
  name: "mongodb",
  startState: () => ({ inComment: false, last: " " }),
  token,
  languageData: { commentTokens: { line: "//", block: { open: "/*", close: "*/" } }, closeBrackets: { brackets: ["(", "[", "{", "'", '"', "`"] } },
});

const methods = (list: [string, string][], boost = 0): Completion[] => list.map(([name, info]) => ({ label: name, type: "method", detail: info, apply: `${name}(`, boost }));

/** The completion of a MongoDB console; `tables` are the collections with their sampled fields (core completion). */
export function mongoCompletion(get: () => { tables: CompletionTable[] }) {
  return (ctx: CompletionContext): CompletionResult | null => {
    const before = ctx.state.sliceDoc(Math.max(0, ctx.pos - 4000), ctx.pos);
    const at = mongoCompletionContext(before);
    const tables = get().tables;
    const fieldsOf = (name?: string) => {
      const table = tables.find((t) => t.name === name);
      return table ? table.columns : [...new Set(tables.flatMap((t) => t.columns))].slice(0, 200);
    };
    const from = ctx.pos - at.word.length;
    let options: Completion[] = [];
    switch (at.kind) {
      case "db":
        options = [
          ...tables.map((t): Completion => ({ label: t.name, type: "class", detail: `${t.columns.length} campos`, boost: 2, apply: /^[A-Za-z_$][\w$]*$/.test(t.name) ? t.name : `getCollection(${JSON.stringify(t.name)})` })),
          ...methods(DB_METHODS),
        ];
        break;
      case "collection":
        options = methods(COLLECTION_METHODS);
        break;
      case "cursor":
        options = methods(CURSOR_METHODS);
        break;
      case "operator":
        options = [...new Set(OPERATORS)].map((op) => ({ label: op, type: "keyword" }));
        break;
      case "fieldPath":
        options = fieldsOf(at.collection).map((f) => ({ label: f, type: "property" }));
        break;
      case "field":
        options = [...fieldsOf(at.collection).map((f): Completion => ({ label: f, type: "property", boost: 1, apply: /^[A-Za-z_$][\w$]*$/.test(f) ? f : JSON.stringify(f) })), ...CONSTRUCTORS.map((c) => ({ label: c, type: "type", apply: `${c}(` }))];
        break;
      default:
        if (!ctx.explicit && at.word.length < 1) return null;
        options = [
          { label: "db", type: "keyword", boost: 3 },
          { label: "use", type: "keyword", apply: "use " },
          { label: "show collections", type: "keyword" },
          { label: "show dbs", type: "keyword" },
          ...CONSTRUCTORS.map((c) => ({ label: c, type: "type", apply: `${c}(` })),
        ];
    }
    return options.length ? { from, options, validFor: /^[\w$]*$/ } : null;
  };
}
