// The theme editor's live preview (Ajustes › Editor de tema): the real SQL editor (CodeMirror with the editor's own
// highlighting and chrome, src/editorTheme.ts) on a sample that shows every token, a results grid with every kind of
// cell, the completion list, a dialog and Gib, all reading the live tokens of the theme being edited.

import { bracketMatching, foldGutter, syntaxHighlighting } from "@codemirror/language";
import { PostgreSQL, sql, SQLDialect } from "@codemirror/lang-sql";
import { highlightSelectionMatches } from "@codemirror/search";
import { EditorSelection, EditorState, RangeSetBuilder } from "@codemirror/state";
import { Decoration, drawSelection, EditorView, highlightActiveLine, highlightActiveLineGutter, lineNumbers } from "@codemirror/view";
import { onCleanup, onMount } from "solid-js";
import { editorTheme, sqlFunctionCalls, sqlHighlight } from "../editorTheme";
import { Gib } from "../gib/Gib";
import { ObjIcon } from "../icons";

const SAMPLE = `-- Pedidos abiertos por cliente
SELECT c.id, c."Nombre completo", count(*) AS pedidos,
       sum(p.total) AS total, c.activo = TRUE
FROM ventas.clientes c
JOIN pedidos p ON p.cliente_id = c.id
WHERE p.fecha >= :desde AND p.estado <> 'cerrado'
  AND c.baja IS NULL OR p.total > 100.5
GROUP BY c.id, c."Nombre completo")
DELETE FROM sesiones;`;

/** Where something of the sample is (the n-th occurrence of `text`, or the position right after it). */
function find(text: string, nth = 1): number {
  let at = -1;
  for (let i = 0; i < nth; i++) at = SAMPLE.indexOf(text, at + 1);
  return at;
}

/** The editor's decorations the sample shows without a connection: statement band, search results, a warning. */
function sampleDecorations(state: EditorState) {
  const builder = new RangeSetBuilder<Decoration>();
  const doc = state.doc;
  const marks: [number, number, string][] = [];
  const word = (text: string, nth: number, cls: string) => {
    const at = find(text, nth);
    marks.push([at, at + text.length, cls]);
  };
  for (let n = 2; n <= 8; n++) {
    const line = doc.line(n);
    builder.add(line.from, line.from, Decoration.line({ class: n === 2 ? "cm-stmt cm-stmt-first" : n === 8 ? "cm-stmt cm-stmt-last" : "cm-stmt" }));
  }
  word("pedidos", 2, "cm-searchMatch cm-searchMatch-selected");
  word("pedidos", 3, "cm-searchMatch");
  word("DELETE FROM sesiones", 1, "cm-unfiltered");
  return { lines: builder.finish(), marks: Decoration.set(marks.map(([from, to, cls]) => Decoration.mark({ class: cls }).range(from, to)), true) };
}

/** PostgreSQL with :name parameters, so the sample's :desde shows the Parámetros colour as in a real console. */
const PREVIEW_DIALECT = SQLDialect.define({ ...PostgreSQL.spec, specialVar: ":" });

function PreviewEditor() {
  let host: HTMLDivElement | undefined;
  let view: EditorView | undefined;
  onMount(() => {
    const start = EditorState.create({ doc: SAMPLE });
    const decorations = sampleDecorations(start);
    const sumParen = find("sum(") + 4;
    const stray = find('completo")') + 'completo")'.length;
    const total = find("total", 2);
    view = new EditorView({
      parent: host!,
      state: EditorState.create({
        doc: SAMPLE,
        // A selection, a cursor beside a matched bracket (the active line) and one beside a bracket without a pair.
        selection: EditorSelection.create([EditorSelection.range(total, total + 5), EditorSelection.cursor(stray), EditorSelection.cursor(sumParen)], 2),
        extensions: [
          lineNumbers(),
          highlightActiveLineGutter(),
          highlightActiveLine(),
          foldGutter({ openText: "⌄", closedText: "›" }),
          drawSelection(),
          EditorState.allowMultipleSelections.of(true),
          bracketMatching(),
          highlightSelectionMatches(),
          syntaxHighlighting(sqlHighlight),
          sqlFunctionCalls,
          sql({ dialect: PREVIEW_DIALECT }),
          EditorState.readOnly.of(true),
          EditorView.decorations.of(decorations.lines),
          EditorView.decorations.of(decorations.marks),
          // 12 px at the default interface size, and growing or shrinking with it like the rest of the preview.
          editorTheme("0.9231rem", "var(--mono)"),
          // Cursors show even without the focus: the preview is never focused, and the cursor is a token too.
          EditorView.theme({ ".cm-cursorLayer": { visibility: "visible !important", animation: "none !important" }, ".cm-cursor": { display: "block !important" } }),
        ],
      }),
    });
  });
  onCleanup(() => view?.destroy());
  return <div class="te-s-editor" ref={host} />;
}

/** The real interface in small, with the live tokens. */
export function ThemePreview() {
  return (
    <div class="te-sample" aria-label="Vista previa">
      <div class="te-s-window">
        <div class="te-s-side">
          <div class="tree-row conn"><ObjIcon kind="database" size={14} /><span class="tree-name">ventas</span></div>
          <div class="tree-row selected"><ObjIcon kind="table" size={14} /><span class="tree-name">clientes</span></div>
          <div class="tree-row"><ObjIcon kind="view" size={14} /><span class="tree-name">pedidos_abiertos</span></div>
          <div class="tree-row"><ObjIcon kind="routine" size={14} /><span class="tree-name">total_mes</span></div>
          <div class="tree-row"><ObjIcon kind="index" size={14} /><span class="tree-name">ix_fecha</span></div>
          <div class="te-s-gib"><Gib size={40} plain /></div>
        </div>
        <div class="te-s-main">
          <div class="tabbar">
            <div class="tab on"><span class="tab-strip" style={{ background: "var(--accent)" }} /><span class="tab-title">consulta.sql</span></div>
            <div class="tab"><span class="tab-title">clientes</span><span class="tab-dirty" /></div>
          </div>
          <div class="pane-toolbar">
            <button type="button" class="tb-btn run" tabIndex={-1}>▶ Ejecutar</button>
            <button type="button" class="tb-icon on" tabIndex={-1}><ObjIcon kind="table" size={14} /></button>
            <span class="tag warn">Transacción</span>
          </div>
          <div class="te-s-code">
            <PreviewEditor />
          </div>
        </div>
      </div>
      <div class="te-s-grid" aria-hidden="true">
        <div class="te-s-row head"><span>id</span><span>nombre</span><span>alta</span><span>activo</span><span>saldo</span></div>
        <div class="te-s-row"><span class="num">1</span><span>Ana</span><span class="date">2024-03-01</span><span class="yes">✓ true</span><span class="num">1.250,00</span></div>
        <div class="te-s-row alt"><span class="num">2</span><span class="sel">Luis</span><span class="null">NULL</span><span class="no">✗ false</span><span class="num">310,40</span></div>
        <div class="te-s-row"><span class="num">3</span><span class="mod">Marta</span><span class="date">2025-01-15</span><span class="yes">✓ true</span><span class="num match">0,00</span></div>
        <div class="te-s-row ins"><span class="num">4</span><span>Nuevo</span><span class="null">NULL</span><span class="null">NULL</span><span class="num">12,00</span></div>
        <div class="te-s-row del"><span class="num">5</span><span>Borrado</span><span class="date">2023-11-30</span><span class="no">✗ false</span><span class="num">7,25</span></div>
      </div>
      <div class="te-s-popups">
        <div class="te-s-tip" aria-hidden="true">
          <div class="te-s-tip-item on"><span>clientes</span><small>tabla</small></div>
          <div class="te-s-tip-item"><span>cliente_id</span><small>integer</small></div>
          <div class="te-s-tip-item"><span>coalesce</span><small>función</small></div>
        </div>
        <div class="te-s-dialog" aria-hidden="true">
          <div class="field"><span>Nombre</span><input tabIndex={-1} value="Producción" readOnly /></div>
          <div class="te-s-buttons">
            <span class="te-s-state ok">Conectado</span>
            <span class="te-s-state warn">Aviso</span>
            <span class="te-s-state err">Error</span>
            <span class="spacer" />
            <button type="button" class="btn tiny" tabIndex={-1}>Cancelar</button>
            <button type="button" class="btn tiny primary" tabIndex={-1}>Guardar</button>
          </div>
        </div>
      </div>
    </div>
  );
}
