// Checks for src/themes.ts (custom themes) and the theme tokens in src/App.css:
// node --experimental-strip-types dev/themes-check.ts
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  ALL_TOKENS,
  BUILTIN_THEMES,
  CONTRAST_PAIRS,
  CUSTOM_PREFIX,
  blankTheme,
  duplicateTheme,
  exportThemeJson,
  importThemeJson,
  themeAccent,
  isSafeColor,
  isSafeFont,
  newThemeId,
  radiusVars,
  readCustomThemes,
  resolveTheme,
  sanitizeEditorMetrics,
  sanitizeStyles,
  sanitizeTheme,
  STYLE_TOKENS,
  THEME_PROPERTIES,
  themeChangeCount,
  themeProposalProblems,
  themeSubmissionUrl,
  themeVars,
  uniqueThemeName,
} from "../src/themes.ts";
import { contrastOf, parseColor, wcagLevel } from "../src/contrast.ts";
import type { FlairOverrides } from "../src/flair.ts";

// ---- colours a theme may hold
for (const ok of ["#fff", "#1a1918", "#1a191880", "rgb(1 2 3)", "rgb(1, 2, 3, 0.5)", "rgb(236 234 228 / 0.06)", "hsl(20 50% 40%)", "color-mix(in srgb, var(--accent) 14%, transparent)", "transparent", "rebeccapurple"]) {
  assert.ok(isSafeColor(ok), `${ok} should be accepted`);
}
for (const bad of ["", "url(http://x/y.png)", "red; background: url(x)", "image-set('a.png' 1x)", "var(evil)", "rgb(1 2 3", "expression(alert(1))", "attr(data-x)", "x".repeat(200), "env(safe-area-inset-top)", "red}body{display:none"]) {
  assert.ok(!isSafeColor(bad), `${bad} should be refused`);
}
assert.ok(isSafeFont("JetBrains Mono"));
assert.ok(isSafeFont("Segoe UI Variable"));
assert.ok(!isSafeFont('Inter", url(x)'));
assert.ok(!isSafeFont(""));

// ---- names and ids
assert.equal(uniqueThemeName("Mi tema", []), "Mi tema");
assert.equal(uniqueThemeName("Mi tema", ["mi tema"]), "Mi tema (2)");
assert.equal(uniqueThemeName("Mi tema (2)", ["Mi tema", "Mi tema (2)"]), "Mi tema (3)");
assert.equal(uniqueThemeName("  ", []), "Tema");
assert.notEqual(newThemeId(1, 0.1), newThemeId(1, 0.2));
assert.match(newThemeId(), /^[\w-]{1,40}$/);

const base = blankTheme("a1", "Noche", "fjord");
const edited = { ...base, colors: { "--bg": "#101010", "--accent": "#3b82f6" }, uiFont: "Segoe UI", editorFont: "Cascadia Code", radius: 4, rowHeight: 28, shadow: "none" as const, motionScale: 1.5 };
const copy = duplicateTheme(edited, "b2", ["Noche"]);
assert.equal(copy.name, "Noche (copia)");
assert.equal(copy.id, "b2");
copy.colors["--bg"] = "#000";
assert.equal(edited.colors["--bg"], "#101010", "a duplicate does not share its colours with the original");

// ---- what a theme sets on <html>
const vars = themeVars(edited);
assert.equal(vars["--bg"], "#101010");
assert.equal(vars["--accent"], "#3b82f6");
assert.match(vars["--sans"], /^"Segoe UI", "Inter"/);
assert.match(vars["--mono"], /^"Cascadia Code", "JetBrains Mono"/);
assert.equal(vars["--radius-md"], "4px");
assert.equal(vars["--row-h"], "28px");
assert.equal(vars["--bar-h"], "42px");
assert.equal(vars["--shadow-md"], "none");
assert.equal(vars["--motion-scale"], "1.5");
assert.deepEqual(themeVars(base), {}, "an untouched theme sets nothing: it is its base");
assert.deepEqual(radiusVars(8), { "--radius-xs": "4px", "--radius-sm": "5px", "--radius-md": "8px", "--radius-lg": "12px", "--radius-xl": "14px" });

// ---- export → import on a fresh data folder gives the same theme (new id, same look)
const file = exportThemeJson(edited);
assert.ok(!file.includes('"id"'), "the file carries no id");
const back = importThemeJson(file, "fresh1", []);
assert.deepEqual(themeVars(back), themeVars(edited), "an imported theme looks the same");
assert.equal(back.name, "Noche");
assert.equal(back.base, "fjord");
assert.equal(importThemeJson(file, "fresh2", ["Noche"]).name, "Noche (2)");
assert.throws(() => importThemeJson("{", "x", []), /JSON/);
assert.throws(() => importThemeJson('{"kind":"other"}', "x", []), /no es un tema/);
assert.throws(() => importThemeJson('{"kind":"celer-theme","version":9,"base":"dark"}', "x", []), /más nueva/);
assert.throws(() => importThemeJson('{"kind":"celer-theme","version":1,"base":"neon"}', "x", []), /base/);
// A file that sets anything a theme cannot have is refused as a whole, saying what is wrong (not silently cleaned).
const hostileFile = { kind: "celer-theme", version: 1, name: "<img src=x onerror=alert(1)>", base: "dark", colors: { "--bg": "url(http://x)", "--text": "#eee", "--unknown": "#fff", "--sans": "#000" }, fonts: { ui: 'A", url(x)' }, radius: 9999, rowHeight: -5, motionScale: 1e9, shadow: "huge" };
assert.throws(() => importThemeJson(JSON.stringify(hostileFile), "h1", []), (err: Error) => {
  for (const part of ["no se importa", "--bg", "color desconocido --unknown", "color desconocido --sans", "fuente de la interfaz", "radio 9999", "alto de fila -5", "velocidad", "sombras huge"]) {
    assert.ok(err.message.includes(part), `the refusal names ${part}: ${err.message}`);
  }
  return true;
});
for (const bad of [
  { colors: { "--bg": "expression(alert(1))" } },
  { colors: { "--bg": "red; } body { display: none" } },
  { colors: JSON.parse('{"__proto__": "#fff"}') },
  { fonts: { editor: 'Consolas", monospace; x: url(y)' } },
  { radius: 4.5 },
  { rowHeight: 40 },
  { motionScale: 0 },
  { name: "a\u0000b" },
]) {
  assert.throws(() => importThemeJson(JSON.stringify({ kind: "celer-theme", version: 1, base: "dark", ...bad }), "h2", []), /no se importa/, JSON.stringify(bad));
}
assert.ok(!("polluted" in {}), "no prototype pollution");
// The same values read from settings.json are cleaned instead (a damaged settings file still opens).
const cleaned = sanitizeTheme({ ...hostileFile, id: "h3" });
assert.deepEqual(cleaned?.colors, { "--text": "#eee" });
assert.equal(cleaned?.uiFont, "");
assert.equal(cleaned?.radius, 16);
assert.equal(cleaned?.rowHeight, 20);
assert.equal(cleaned?.motionScale, 2);
assert.equal(cleaned?.shadow, "base");
// Optional fields left out, a null radius/row height and empty fonts are fine.
assert.equal(importThemeJson('{"kind":"celer-theme","version":1,"base":"sand","radius":null,"rowHeight":null,"fonts":{"ui":"","editor":""}}', "ok", []).base, "sand");

// ---- settings.json: damaged entries are left out, duplicates once
const kept = readCustomThemes([edited, { ...edited }, { id: "z", base: "nope" }, null, "x", { ...base, id: "../evil" }]);
assert.deepEqual(kept.map((theme) => theme.id), ["a1"]);
assert.equal(sanitizeTheme({ id: "a", base: "dark" })?.name, "Tema sin nombre");
assert.deepEqual(readCustomThemes(undefined), []);

// ---- choosing: built-in, custom, system light/dark, a deleted custom theme
const themes = [edited];
const pick = (choice: string, systemDark: boolean, lightChoice = "light", darkChoice = "dark") => resolveTheme(choice, { systemDark, lightChoice, darkChoice, themes });
assert.equal(pick("sand", true).base, "sand");
assert.equal(pick(`${CUSTOM_PREFIX}a1`, false).base, "fjord");
assert.equal(pick(`${CUSTOM_PREFIX}a1`, false).custom?.id, "a1");
assert.equal(pick("system", false).base, "light");
assert.equal(pick("system", true).base, "dark");
assert.equal(pick("system", true, "light", `${CUSTOM_PREFIX}a1`).custom?.id, "a1", "a custom theme follows the system's dark mode");
assert.equal(pick("system", false, "contrast-light", `${CUSTOM_PREFIX}a1`).base, "contrast-light");
assert.equal(pick(`${CUSTOM_PREFIX}gone`, true).base, "dark", "a deleted theme falls back");
assert.equal(pick(`${CUSTOM_PREFIX}gone`, false).custom, null);
assert.equal(pick("system", true, "light", "system").base, "dark");

// ---- every editable token exists in App.css, every contrast pair names editable tokens
const css = readFileSync(new URL("../src/App.css", import.meta.url), "utf8");
for (const token of ALL_TOKENS) assert.ok(css.includes(`${token}:`), `${token} is not defined in App.css`);
for (const pair of CONTRAST_PAIRS) {
  assert.ok(ALL_TOKENS.has(pair.fg) && ALL_TOKENS.has(pair.bg), `${pair.fg} / ${pair.bg} are not editable tokens`);
}
for (const theme of BUILTIN_THEMES) {
  if (theme.id !== "dark") assert.ok(css.includes(`:root[data-theme="${theme.id}"]`), `${theme.id} has no block in App.css`);
}
// The radius tokens a theme sets are the ones components read (no hard-coded radius beyond hairlines and pills).
for (const m of css.matchAll(/border-radius:\s*([^;}]*)/g)) {
  for (const px of m[1].matchAll(/(\d+)px/g)) assert.ok(Number(px[1]) <= 2 || Number(px[1]) >= 18, `border-radius: ${m[1]} is not a token`);
}

// ---- colour parsing as the browser reports computed colours
assert.deepEqual(parseColor("rgb(10, 20, 30)"), { r: 10, g: 20, b: 30, a: 1 });
assert.deepEqual(parseColor("rgba(10, 20, 30, 0.5)"), { r: 10, g: 20, b: 30, a: 0.5 });
assert.deepEqual(parseColor("rgb(10 20 30 / 50%)"), { r: 10, g: 20, b: 30, a: 0.5 });
assert.deepEqual(parseColor("color(srgb 1 0 0.5 / 0.25)"), { r: 255, g: 0, b: 127.5, a: 0.25 });
assert.deepEqual(parseColor("#ff000080"), { r: 255, g: 0, b: 0, a: 128 / 255 });
assert.equal(parseColor("hsl(0 0% 0%)"), null);
assert.equal(parseColor("color(display-p3 1 0 0)"), null);
assert.equal(contrastOf("#000", "#fff"), 21);
assert.equal(contrastOf("rgb(0 0 0 / 0)", "#fff"), 1, "invisible text has no contrast");
// Translucent background over a dark surface: what the eye sees is the mix.
const onDark = contrastOf("#ffffff", "rgb(255 255 255 / 0.1)", "#000000")!;
assert.ok(onDark > 10 && onDark < 21, `got ${onDark}`);
assert.equal(contrastOf("nope", "#fff"), null);
assert.equal(wcagLevel(7.2), "AAA");
assert.equal(wcagLevel(4.6), "AA");
assert.equal(wcagLevel(3.1), "AA grande");
assert.equal(wcagLevel(2), "");

// Gentleman Sexy brings its pink accent while the accent is still the default one; a chosen accent wins.
assert.equal(themeAccent("gentleman", "#D97757", "#D97757"), "#FF4DA6", "Gentleman: default accent becomes pink");
assert.equal(themeAccent("gentleman", "#d97757", "#D97757"), "#FF4DA6", "default accent compared without case");
assert.equal(themeAccent("gentleman", "#3B82F6", "#D97757"), "#3B82F6", "Gentleman: a chosen accent is kept");
// Any built-in theme with its own accent does the same; the others leave the accent alone.
for (const theme of BUILTIN_THEMES as readonly { id: (typeof BUILTIN_THEMES)[number]["id"]; accent?: string }[]) {
  assert.equal(themeAccent(theme.id, "#D97757", "#D97757"), theme.accent ?? "#D97757", `${theme.id}: accent with the default one`);
  assert.equal(themeAccent(theme.id, "#3B82F6", "#D97757"), "#3B82F6", `${theme.id}: a chosen accent is kept`);
}

// Flair travels with a custom theme: saved and exported only when set, checked on import, kept by a duplicate.
const flairy = { ...blankTheme("f1", "Friki", "phosphor"), flair: { rider: "duck" as const, gib: { head: "wizard" as const, eyes: "none" as const } } };
const flairFile = exportThemeJson(flairy);
assert.deepEqual(JSON.parse(flairFile).flair, { rider: "duck", gib: { head: "wizard", eyes: "none" } }, "flair exported");
assert.equal(JSON.parse(exportThemeJson(blankTheme("f2", "Llano", "dark"))).flair, undefined, "no flair key without flair");
assert.deepEqual(importThemeJson(flairFile, "f3", []).flair, { rider: "duck", gib: { head: "wizard", eyes: "none" } }, "flair imported");
assert.throws(() => importThemeJson(JSON.stringify({ kind: "celer-theme", version: 1, base: "dark", flair: { rider: "ufo" } }), "f4", []), /adorno/);
assert.throws(() => importThemeJson(JSON.stringify({ kind: "celer-theme", version: 1, base: "dark", flair: { evil: 1 } }), "f5", []), /estilo desconocido/);
assert.deepEqual(sanitizeTheme({ id: "f6", base: "dark", flair: { loader: "retro", rider: "nope", gib: { head: "cap", eyes: "jetpack" } } })?.flair, { loader: "retro", gib: { head: "cap" } }, "bad flair fields dropped from settings");
assert.deepEqual(sanitizeTheme({ id: "f7", base: "dark" })?.flair, {}, "a theme from an older version has no flair");
// Theme files from v2.7-2.8 named Gib's accessories in a list: they still import, one per slot, the rest emptied.
assert.deepEqual(importThemeJson(JSON.stringify({ kind: "celer-theme", version: 1, base: "dark", flair: { gib: ["mustache", "glasses"] } }), "f9", []).flair.gib, { head: "none", eyes: "glasses", face: "mustache", neck: "none", hand: "none", back: "none" }, "old Gib list imported");
assert.throws(() => importThemeJson(JSON.stringify({ kind: "celer-theme", version: 1, base: "dark", flair: { gib: { head: "glasses" } } }), "f10", []), /accesorios de Gib/);
assert.deepEqual(duplicateTheme(flairy, "f8", []).flair, flairy.flair, "a duplicate keeps the flair");

// ---- the SQL editor and grid in detail (#theme-editor): text styles, editor metrics, finer tokens, format version
const styled = {
  ...blankTheme("s1", "Tinta", "light"),
  colors: { "--syntax-operator": "#ff0000", "--grid-null": "#888888" },
  styles: { "--syntax-keyword": { bold: true }, "--syntax-comment": { italic: false, underline: true } },
  editor: { fontSize: 15, lineHeight: 1.8, letterSpacing: 0.5, ligatures: false, cursorWidth: 3 },
  author: "Ana",
  description: "Claro y con negritas",
};
const styledVars = themeVars(styled);
assert.equal(styledVars["--syntax-keyword-weight"], "700");
assert.equal(styledVars["--syntax-comment-style"], "normal", "comments can drop their italics");
assert.equal(styledVars["--syntax-comment-decoration"], "underline");
assert.equal(styledVars["--editor-font-size"], "15px");
assert.equal(styledVars["--editor-line-height"], "1.8");
assert.equal(styledVars["--editor-letter-spacing"], "0.5px");
assert.equal(styledVars["--editor-ligatures"], "none");
assert.equal(styledVars["--editor-cursor-width"], "3px");
for (const name of Object.keys(styledVars)) assert.ok(THEME_PROPERTIES.includes(name), `${name} is cleared when another theme is applied`);
const styledFile = JSON.parse(exportThemeJson(styled));
assert.equal(styledFile.version, 2, "a theme with the new parts is written as version 2");
assert.equal(styledFile.author, "Ana");
assert.deepEqual(styledFile.editor, styled.editor);
assert.equal(JSON.parse(exportThemeJson(edited)).version, 1, "a theme with only version-1 parts stays readable by older versions");
// Flair: what 2.8 read stays version 1; the new choices (which 2.8 would refuse as invalid) need version 2.
const flairVersion = (flair: FlairOverrides) => JSON.parse(exportThemeJson({ ...blankTheme("v1", "Estilo", "dark"), flair })).version;
assert.equal(flairVersion({ loader: "retro", rider: "duck", splash: "geek" }), 1, "2.8 flair stays version 1");
assert.equal(flairVersion({ loader: "orbit" }), 2, "a new loader style needs version 2");
assert.equal(flairVersion({ rider: "snail" }), 2, "a new rider needs version 2");
assert.equal(flairVersion({ gib: { head: "cap" } }), 2, "the Gib outfit by slot needs version 2");
assert.equal(flairVersion({ appIcon: "brand" }), 2, "the app icon choice needs version 2");
const styledBack = importThemeJson(exportThemeJson(styled), "s2", []);
assert.deepEqual(themeVars(styledBack), styledVars, "styles and metrics survive export → import");
assert.equal(styledBack.description, "Claro y con negritas");
// Older themes (settings.json, files) have none of it and keep looking the same.
const old = sanitizeTheme({ id: "o1", base: "dark", colors: { "--bg": "#000" } })!;
assert.deepEqual([old.styles, old.editor, old.author, old.description], [{}, {}, "", ""]);
// Styles equal to the base's are not kept; unknown tokens and non-booleans are dropped from settings, refused in files.
assert.deepEqual(sanitizeStyles({ "--syntax-comment": { italic: true }, "--syntax-keyword": { bold: "yes" }, "--bg": { bold: true } }), {});
assert.deepEqual(sanitizeEditorMetrics({ fontSize: 99, lineHeight: 1.234, letterSpacing: "x", ligatures: true }), { fontSize: 24, lineHeight: 1.25, ligatures: true });
for (const bad of [
  { styles: { "--bg": { bold: true } } },
  { styles: { "--syntax-keyword": { bold: 1 } } },
  { styles: { "--syntax-keyword": { blink: true } } },
  { styles: [] },
  { editor: { fontSize: 200 } },
  { editor: { zoom: 2 } },
  { editor: { ligatures: "no" } },
  { author: "x".repeat(61) },
  { description: "a\u0007b" },
]) {
  assert.throws(() => importThemeJson(JSON.stringify({ kind: "celer-theme", version: 2, base: "dark", ...bad }), "s3", []), /no se importa/, JSON.stringify(bad));
}
assert.equal(importThemeJson(JSON.stringify({ kind: "celer-theme", version: 2, base: "dark", description: "línea 1\nlínea 2" }), "s4", []).description, "línea 1\nlínea 2");
assert.throws(() => importThemeJson('{"kind":"celer-theme","version":3,"base":"dark"}', "x", []), /más nueva/);
// Every syntax token takes a text style; every token the editor's look reads is editable or a metric.
assert.ok(STYLE_TOKENS.has("--syntax-keyword") && STYLE_TOKENS.has("--syntax-error") && !STYLE_TOKENS.has("--editor-bg"));
const editorLook = readFileSync(new URL("../src/editorTheme.ts", import.meta.url), "utf8");
for (const m of editorLook.matchAll(/var\((--(?:syntax|editor|grid)-[\w-]+)/g)) {
  if (m[1].includes("${")) continue;
  assert.ok(ALL_TOKENS.has(m[1]) || THEME_PROPERTIES.includes(m[1]), `${m[1]} (src/editorTheme.ts) cannot be set by a theme`);
}
const gridLook = readFileSync(new URL("../src/components/Grid.tsx", import.meta.url), "utf8");
for (const m of gridLook.matchAll(/v\("(--grid-[\w-]+)"/g)) if (m[1] !== "--grid-sel-strong") assert.ok(ALL_TOKENS.has(m[1]), `${m[1]} (Grid.tsx) is not editable`);

// ---- proposing a theme to the project: checks and the prefilled GitHub form
assert.deepEqual(themeProposalProblems(styled), []);
assert.equal(themeProposalProblems(blankTheme("p1", "Mi tema", "dark")).length, 2, "default name and nothing changed");
assert.ok(themeProposalProblems({ ...styled, name: "Mi tema (3)" })[0].includes("nombre"));
const url = new URL(themeSubmissionUrl({ ...styled, name: "Noche & día" }));
assert.equal(`${url.origin}${url.pathname}`, "https://github.com/e-omunoz/celer/issues/new");
assert.equal(url.searchParams.get("template"), "theme_submission.yml");
assert.equal(url.searchParams.get("labels"), "theme-submission");
assert.equal(url.searchParams.get("title"), "Tema: Noche & día");
assert.equal(url.searchParams.get("name"), "Noche & día");
assert.equal(url.searchParams.get("author"), "Ana");
assert.equal(url.searchParams.get("description"), "Claro y con negritas");
assert.ok(!themeSubmissionUrl(styled).includes(" ") && !themeSubmissionUrl(styled).includes("+"), "spaces are %20, not + (GitHub's forms keep a + literally)");
const anon = new URL(themeSubmissionUrl({ ...styled, author: "", description: "" }));
assert.equal(anon.searchParams.get("author"), null);
assert.match(anon.searchParams.get("description")!, /^Basado en «Celer Claro», 2 colores cambiados/);
assert.ok(themeChangeCount(styled) >= 5);
// A new theme carries its base's accent (the editor puts it there): alone it changes nothing.
assert.equal(themeChangeCount({ ...blankTheme("p2", "Rosa", "gentleman"), colors: { "--accent": "#ff4da6" } }), 0, "the base accent is no change");
assert.equal(themeChangeCount({ ...blankTheme("p3", "Oscuro", "dark"), colors: { "--accent": "#D97757" } }), 0, "Celer's accent on a base without its own");
assert.equal(themeChangeCount({ ...blankTheme("p4", "Azul", "dark"), colors: { "--accent": "#3B82F6" } }), 1, "another accent is a change");

console.log("themes-check: ok");
