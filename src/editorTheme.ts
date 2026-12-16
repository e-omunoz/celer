// The SQL editor's look, shared by the editor (components/Editor.tsx) and the theme editor's live preview
// (components/ThemePreview.tsx). Every colour, text style and metric is a custom property (App.css, src/themes.ts),
// so a custom theme reaches all of it; the fallbacks are what the editor looked like before themes could change it.

import { HighlightStyle } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import type { Extension } from "@codemirror/state";
import { tags } from "@lezer/highlight";

/** Colour plus the theme's bold/italic/underline for one syntax token (src/themes.ts, styleVars). */
const token = (name: string, italic = false) => ({
  color: `var(${name})`,
  fontWeight: `var(${name}-weight, normal)`,
  fontStyle: `var(${name}-style, ${italic ? "italic" : "normal"})`,
  textDecoration: `var(${name}-decoration, none)`,
});

export const sqlHighlight = HighlightStyle.define([
  { tag: [tags.keyword, tags.operatorKeyword, tags.modifier], ...token("--syntax-keyword") },
  { tag: [tags.function(tags.variableName), tags.function(tags.name), tags.standard(tags.name)], ...token("--syntax-function") },
  { tag: [tags.typeName, tags.standard(tags.typeName)], ...token("--syntax-type") },
  { tag: tags.special(tags.string), ...token("--syntax-quoted") },
  { tag: tags.string, ...token("--syntax-string") },
  { tag: tags.number, ...token("--syntax-number") },
  { tag: [tags.bool, tags.null], ...token("--syntax-literal") },
  { tag: [tags.comment, tags.lineComment, tags.blockComment], ...token("--syntax-comment", true) },
  { tag: [tags.special(tags.variableName), tags.variableName], ...token("--syntax-param") },
  { tag: [tags.className, tags.namespace, tags.propertyName], ...token("--syntax-table") },
  { tag: tags.special(tags.name), ...token("--syntax-table") },
  { tag: tags.operator, ...token("--syntax-operator") },
  { tag: [tags.paren, tags.brace, tags.squareBracket, tags.bracket], ...token("--syntax-bracket") },
  { tag: [tags.punctuation, tags.separator], ...token("--syntax-punct") },
  { tag: tags.invalid, ...token("--syntax-error") },
  { tag: tags.name, ...token("--syntax-identifier") },
]);

/** The editor's chrome: background, gutter, cursor, selection, matches, tooltips, completion list, fold marks. */
export function editorTheme(fontSize: number, fontFamily: string): Extension {
  return EditorView.theme({
    "&": { height: "100%", fontSize: `var(--editor-font-size, ${fontSize}px)`, background: "var(--editor-bg)", color: "var(--editor-fg)" },
    ".cm-scroller": {
      fontFamily,
      lineHeight: "var(--editor-line-height, 1.55)",
      letterSpacing: "var(--editor-letter-spacing, normal)",
      fontVariantLigatures: "var(--editor-ligatures, normal)",
    },
    ".cm-scroller::-webkit-scrollbar-thumb": { backgroundColor: "var(--editor-scrollbar)" },
    ".cm-content": { padding: "8px 0", caretColor: "var(--editor-cursor)" },
    ".cm-gutters": { background: "var(--editor-gutter-bg)", border: "none", color: "var(--editor-gutter-fg)", paddingLeft: "6px" },
    ".cm-lineNumbers .cm-gutterElement": { padding: "0 10px 0 6px", minWidth: "32px", fontSize: "0.9em" },
    ".cm-activeLine": { background: "var(--editor-active-line)" },
    ".cm-activeLineGutter": { background: "var(--editor-active-gutter-bg)", color: "var(--editor-active-gutter-fg)" },
    ".cm-foldGutter .cm-gutterElement": { color: "var(--editor-fold)", cursor: "pointer", padding: "0 4px" },
    ".cm-foldPlaceholder": { background: "var(--editor-match)", border: "1px solid var(--editor-fold)", color: "var(--editor-fold)", borderRadius: "var(--radius-xs)" },
    "&.cm-focused": { outline: "none" },
    ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--editor-cursor)", borderLeftWidth: "var(--editor-cursor-width, 2px)" },
    ".cm-selectionBackground": { background: "var(--editor-selection-blur) !important" },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, ::selection": { background: "var(--editor-selection) !important" },
    ".cm-selectionMatch": { background: "var(--editor-match)" },
    ".cm-matchingBracket, &.cm-focused .cm-matchingBracket": { background: "var(--editor-bracket)", outline: "1px solid var(--border-strong)", color: "inherit" },
    ".cm-nonmatchingBracket, &.cm-focused .cm-nonmatchingBracket": { background: "var(--editor-bracket-bad)", color: "inherit" },
    ".cm-searchMatch": { background: "var(--editor-search)", outline: "1px solid var(--editor-search-outline)" },
    ".cm-searchMatch.cm-searchMatch-selected": { background: "var(--editor-search-current)" },
    ".cm-tooltip": {
      background: "var(--editor-tooltip-bg)",
      color: "var(--editor-tooltip-fg)",
      border: "1px solid var(--editor-tooltip-border)",
      borderRadius: "var(--radius-md)",
      boxShadow: "var(--shadow-lg)",
      overflow: "hidden",
    },
    ".cm-tooltip-autocomplete > ul": { fontFamily: "var(--mono)", fontSize: "12.5px", maxHeight: "18em", padding: "4px" },
    ".cm-tooltip-autocomplete > ul > li": { padding: "3px 8px", borderRadius: "var(--radius-sm)", lineHeight: "1.5" },
    ".cm-tooltip-autocomplete > ul > li[aria-selected]": { background: "var(--editor-completion-sel)", color: "var(--editor-completion-sel-fg)" },
    ".cm-completionDetail": { color: "var(--editor-completion-detail)", fontStyle: "normal", marginLeft: "8px" },
    ".cm-completionIcon": { opacity: "0.75", width: "1.2em" },
    ".cm-stmt": { background: "var(--editor-stmt)" },
    ".cm-table-link": { textDecoration: "underline", textUnderlineOffset: "3px", color: "var(--accent)", cursor: "pointer" },
    ".cm-var-tip": { padding: "4px 8px", fontFamily: "var(--mono)", fontSize: "12px", color: "var(--editor-tooltip-fg)" },
    ".cm-var-tip code": { color: "var(--syntax-param)" },
    ".cm-unfiltered": { textDecoration: "underline wavy var(--editor-lint-warning)", textUnderlineOffset: "3px", textDecorationSkipInk: "none" },
  });
}
