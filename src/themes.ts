// Custom themes (Ajustes › Apariencia › Editor de tema): a built-in theme as the base plus the tokens the user
// changed, fonts, radius, row height, shadows and animation speed. A theme is applied as inline custom properties
// on <html> over its base's `data-theme` (state.ts, applyTheme), so every component that reads the tokens follows
// it, tear-off windows included (the settings are shared). Pure logic: no DOM here (dev/themes-check.ts).
//
// Adding a built-in theme: one entry in BUILTIN_THEMES (its flair and own accent included) and its token block in
// App.css (`:root[data-theme="<id>"]`); the type, the command palette, the light/dark switch and the contrast checks
// all read this list.

import { compactFlair, flairProblems, sanitizeFlair, type FlairOverrides } from "./flair.ts";

export interface BuiltinThemeInfo {
  id: string;
  label: string;
  light: boolean;
  /** The theme's own accent, shown while the user keeps the default one (Ajustes › Apariencia); a chosen one wins. */
  accent?: string;
  /** What the theme brings besides colours (src/flair.ts); custom themes based on it start from it. */
  flair?: FlairOverrides;
}

export const BUILTIN_THEMES = [
  { id: "dark", label: "Celer Oscuro", light: false },
  { id: "light", label: "Celer Claro", light: true },
  { id: "darcula", label: "Darcula", light: false },
  { id: "fjord", label: "Fjord", light: false },
  {
    id: "gentleman",
    label: "Gentleman Sexy",
    light: false,
    accent: "#FF4DA6",
    flair: { loader: "elegant", rider: "mustache", splash: "gentleman", gib: { head: "tophat", face: "mustache", neck: "bowtie" }, appIcon: "brand" },
  },
  {
    id: "synthwave",
    label: "Synthwave",
    light: false,
    accent: "#FF3EC8",
    flair: { loader: "retro", splashBg: "grid", rider: "rocket", splash: "retro", gib: { eyes: "sunglasses", back: "jetpack" }, appIcon: "brand" },
  },
  {
    id: "phosphor",
    label: "Fósforo",
    light: false,
    accent: "#39FF6A",
    flair: { loader: "terminal", rider: "invader", splash: "geek", gib: { head: "headphones", neck: "badge" }, appIcon: "brand" },
  },
  { id: "sand", label: "Sand", light: true },
  { id: "contrast", label: "Alto contraste oscuro", light: false },
  { id: "contrast-light", label: "Alto contraste claro", light: true },
] as const satisfies readonly BuiltinThemeInfo[];

export type BuiltinTheme = (typeof BUILTIN_THEMES)[number]["id"];

/**
 * Community themes (themes/community/<slug>/, docs/THEMES.md): custom themes that ship with the app, chosen as
 * "custom:community-<slug>" next to the built-in ones and read-only. src/communityThemes.ts bundles and registers
 * them at start-up; this module stays pure, so the list is empty in the node checks unless a check registers some.
 */
export const COMMUNITY_ID_PREFIX = "community-";
const communityList: CustomTheme[] = [];

export function registerCommunityThemes(themes: CustomTheme[]): void {
  for (const theme of themes) if (!communityList.some((item) => item.id === theme.id)) communityList.push(theme);
}

export function communityThemes(): readonly CustomTheme[] {
  return communityList;
}

export function isCommunityTheme(id: string): boolean {
  return id.startsWith(COMMUNITY_ID_PREFIX) && communityList.some((theme) => theme.id === id);
}

/** A built-in theme's entry, with the optional fields typed (accent, flair). */
export function builtinTheme(id: string): BuiltinThemeInfo | undefined {
  return (BUILTIN_THEMES as readonly BuiltinThemeInfo[]).find((theme) => theme.id === id);
}

/** The accent a built-in theme shows: its own accent while the user keeps the default one; a chosen accent is kept. */
export function themeAccent(theme: BuiltinTheme, accent: string, defaultAccent: string): string {
  const own = builtinTheme(theme)?.accent;
  return own && accent.toLowerCase() === defaultAccent.toLowerCase() ? own : accent;
}

/** A custom theme's id in `settings.theme` (and in the system light/dark choices): "custom:<id>". */
export const CUSTOM_PREFIX = "custom:";

export type ShadowLevel = "base" | "none" | "soft" | "strong";

export interface CustomTheme {
  id: string;
  name: string;
  base: BuiltinTheme;
  /** Token → CSS colour, only the ones that differ from the base. */
  colors: Record<string, string>;
  /** Interface font family ("" keeps the base's). */
  uiFont: string;
  /** Editor and grid font family ("" keeps the base's). */
  editorFont: string;
  /** Corner radius of panels and controls in px (--radius-md; the others follow), null keeps the base's. */
  radius: number | null;
  /** Height of rows (explorer, grid) in px, null follows Ajustes › Densidad. */
  rowHeight: number | null;
  shadow: ShadowLevel;
  /** Animation durations are multiplied by this (0.5 quicker … 2 slower). */
  motionScale: number;
  /** Loaders, rider, captions, Gib and app icon (src/flair.ts): only what differs from the base theme's. */
  flair: FlairOverrides;
  /** Bold/italic/underline of the syntax tokens: only what differs from the base (STYLE_DEFAULTS). */
  styles: Record<string, TextStyle>;
  /** The SQL editor's metrics: only what the theme fixes (the rest follows Ajustes › Editor and the base). */
  editor: EditorMetrics;
  /** Who made it and what it is about (shown when the theme is proposed to the project). */
  author: string;
  description: string;
}

export interface TextStyle {
  bold?: boolean;
  italic?: boolean;
  underline?: boolean;
}

export interface EditorMetrics {
  /** Font size in px (overrides Ajustes › Editor's size while the theme is in use). */
  fontSize?: number;
  /** Line height as a multiple of the font size. */
  lineHeight?: number;
  /** Space between letters in px (may be negative). */
  letterSpacing?: number;
  /** Ligatures of fonts that have them (=> ≠ ...): false turns them off. */
  ligatures?: boolean;
  /** Cursor width in px. */
  cursorWidth?: number;
}

export const EDITOR_METRICS: { key: Exclude<keyof EditorMetrics, "ligatures">; label: string; min: number; max: number; step: number; unit: string; fallback: number }[] = [
  { key: "fontSize", label: "Tamaño de letra", min: 10, max: 24, step: 1, unit: "px", fallback: 13 },
  { key: "lineHeight", label: "Altura de línea", min: 1.2, max: 2.2, step: 0.05, unit: "×", fallback: 1.55 },
  { key: "letterSpacing", label: "Espacio entre letras", min: -1, max: 3, step: 0.1, unit: "px", fallback: 0 },
  { key: "cursorWidth", label: "Ancho del cursor", min: 1, max: 4, step: 1, unit: "px", fallback: 2 },
];

export const TEXT_STYLES: { key: keyof TextStyle; label: string; short: string }[] = [
  { key: "bold", label: "Negrita", short: "N" },
  { key: "italic", label: "Cursiva", short: "C" },
  { key: "underline", label: "Subrayado", short: "S" },
];

/** What every syntax token looks like in the base themes (comments in italics, the rest plain). */
export const STYLE_DEFAULTS: Record<string, TextStyle> = { "--syntax-comment": { italic: true } };

export interface TokenInfo {
  name: string;
  label: string;
}

export interface TokenGroup {
  id: string;
  label: string;
  tokens: TokenInfo[];
}

/** Every token the editor offers, grouped as the editor shows them. */
export const TOKEN_GROUPS: TokenGroup[] = [
  {
    id: "surfaces",
    label: "Superficies",
    tokens: [
      { name: "--bg", label: "Fondo de la ventana" },
      { name: "--panel", label: "Paneles (explorador, pestañas)" },
      { name: "--surface", label: "Superficie (editor, resultados)" },
      { name: "--surface-alt", label: "Superficie alterna (barras)" },
      { name: "--popover", label: "Menús, diálogos y avisos" },
      { name: "--hover", label: "Al pasar el ratón" },
      { name: "--active", label: "Elemento activo" },
      { name: "--scrim", label: "Velo detrás de los diálogos" },
    ],
  },
  {
    id: "text",
    label: "Texto",
    tokens: [
      { name: "--text", label: "Texto" },
      { name: "--text-muted", label: "Texto secundario" },
      { name: "--text-faint", label: "Texto tenue (pistas, contadores)" },
    ],
  },
  {
    id: "borders",
    label: "Bordes",
    tokens: [
      { name: "--border", label: "Borde" },
      { name: "--border-strong", label: "Borde marcado (campos, botones)" },
      { name: "--focus-ring", label: "Anillo de foco" },
    ],
  },
  {
    id: "accent",
    label: "Acento",
    tokens: [
      { name: "--accent", label: "Acento" },
      { name: "--accent-fg", label: "Texto sobre el acento" },
      { name: "--accent-soft", label: "Acento suave (fondos)" },
      { name: "--accent-text", label: "Texto en color de acento" },
      { name: "--selection", label: "Selección" },
    ],
  },
  {
    id: "states",
    label: "Estados",
    tokens: [
      { name: "--success", label: "Correcto" },
      { name: "--warning", label: "Aviso" },
      { name: "--danger", label: "Peligro / error" },
      { name: "--danger-fg", label: "Texto sobre peligro" },
      { name: "--info", label: "Información" },
      { name: "--run", label: "Botón Ejecutar" },
      { name: "--run-fg", label: "Texto del botón Ejecutar" },
    ],
  },
  {
    id: "syntax",
    label: "Sintaxis SQL",
    tokens: [
      { name: "--syntax-keyword", label: "Palabras clave (SELECT, FROM…)" },
      { name: "--syntax-operator", label: "Operadores (=, +, ||)" },
      { name: "--syntax-function", label: "Funciones" },
      { name: "--syntax-type", label: "Tipos" },
      { name: "--syntax-string", label: "Cadenas" },
      { name: "--syntax-number", label: "Números" },
      { name: "--syntax-literal", label: "Booleanos y NULL" },
      { name: "--syntax-comment", label: "Comentarios" },
      { name: "--syntax-identifier", label: "Identificadores (columnas, alias)" },
      { name: "--syntax-quoted", label: "Identificadores entre comillas" },
      { name: "--syntax-table", label: "Tablas y esquemas" },
      { name: "--syntax-param", label: "Parámetros y variables" },
      { name: "--syntax-punct", label: "Puntuación (, ; .)" },
      { name: "--syntax-bracket", label: "Paréntesis y corchetes" },
      { name: "--syntax-error", label: "Errores de sintaxis" },
    ],
  },
  {
    id: "editor",
    label: "Editor",
    tokens: [
      { name: "--editor-bg", label: "Fondo del editor" },
      { name: "--editor-fg", label: "Texto del editor" },
      { name: "--editor-gutter-bg", label: "Fondo del margen" },
      { name: "--editor-gutter-fg", label: "Números de línea" },
      { name: "--editor-active-line", label: "Línea actual" },
      { name: "--editor-active-gutter-bg", label: "Margen de la línea actual" },
      { name: "--editor-active-gutter-fg", label: "Número de la línea actual" },
      { name: "--editor-cursor", label: "Cursor" },
      { name: "--editor-selection", label: "Selección (con foco)" },
      { name: "--editor-selection-blur", label: "Selección (sin foco)" },
      { name: "--editor-match", label: "Otras apariciones de lo seleccionado" },
      { name: "--editor-stmt", label: "Sentencia actual" },
      { name: "--editor-bracket", label: "Paréntesis emparejado" },
      { name: "--editor-bracket-bad", label: "Paréntesis sin pareja" },
      { name: "--editor-search", label: "Resultados de búsqueda" },
      { name: "--editor-search-outline", label: "Borde de los resultados de búsqueda" },
      { name: "--editor-search-current", label: "Resultado de búsqueda actual" },
      { name: "--editor-lint-warning", label: "Subrayado de avisos (UPDATE/DELETE sin WHERE)" },
      { name: "--editor-fold", label: "Marcas de plegado" },
      { name: "--editor-scrollbar", label: "Barra de desplazamiento" },
    ],
  },
  {
    id: "popups",
    label: "Autocompletado y avisos",
    tokens: [
      { name: "--editor-tooltip-bg", label: "Fondo de la lista y los avisos" },
      { name: "--editor-tooltip-fg", label: "Texto de la lista y los avisos" },
      { name: "--editor-tooltip-border", label: "Borde de la lista y los avisos" },
      { name: "--editor-completion-sel", label: "Sugerencia elegida" },
      { name: "--editor-completion-sel-fg", label: "Texto de la sugerencia elegida" },
      { name: "--editor-completion-detail", label: "Detalle de la sugerencia (tipo, tabla)" },
    ],
  },
  {
    id: "grid",
    label: "Tabla de resultados",
    tokens: [
      { name: "--grid-bg", label: "Fondo" },
      { name: "--grid-fg", label: "Texto" },
      { name: "--grid-head", label: "Cabecera" },
      { name: "--grid-head-fg", label: "Texto de la cabecera" },
      { name: "--grid-line", label: "Líneas" },
      { name: "--grid-alt", label: "Filas alternas (cebra)" },
      { name: "--grid-sel", label: "Selección" },
      { name: "--grid-null", label: "NULL" },
      { name: "--grid-number", label: "Números" },
      { name: "--grid-date", label: "Fechas y horas" },
      { name: "--grid-bool-true", label: "Booleano verdadero" },
      { name: "--grid-bool-false", label: "Booleano falso" },
      { name: "--grid-modified", label: "Celda cambiada" },
      { name: "--grid-inserted", label: "Fila nueva" },
      { name: "--grid-deleted", label: "Fila borrada" },
      { name: "--grid-match", label: "Coincidencia de búsqueda" },
    ],
  },
  {
    id: "objects",
    label: "Explorador",
    tokens: [
      { name: "--obj-db", label: "Bases de datos" },
      { name: "--obj-schema", label: "Esquemas" },
      { name: "--obj-table", label: "Tablas" },
      { name: "--obj-view", label: "Vistas" },
      { name: "--obj-column", label: "Columnas" },
      { name: "--obj-routine", label: "Rutinas" },
      { name: "--obj-key", label: "Claves" },
      { name: "--obj-index", label: "Índices" },
      { name: "--obj-trigger", label: "Disparadores" },
      { name: "--obj-sequence", label: "Secuencias" },
    ],
  },
  {
    id: "flair",
    label: "Logo y efectos",
    tokens: [
      { name: "--brand-1", label: "Logo: tono claro" },
      { name: "--brand-2", label: "Logo: tono medio" },
      { name: "--brand-3", label: "Logo: tono oscuro" },
      { name: "--fx-1", label: "Efectos: color principal (cargadores, adorno)" },
      { name: "--fx-2", label: "Efectos: segundo color" },
      { name: "--fx-3", label: "Efectos: tercer color" },
    ],
  },
  {
    id: "gib",
    label: "Gib",
    tokens: [
      { name: "--gib-fur", label: "Pelo" },
      { name: "--gib-fur-shade", label: "Sombra del pelo y cejas" },
      { name: "--gib-blush", label: "Mejillas" },
      { name: "--gib-tie", label: "Corbata" },
    ],
  },
];

export const ALL_TOKENS = new Set(TOKEN_GROUPS.flatMap((group) => group.tokens.map((token) => token.name)));

/** The tokens that take bold/italic/underline besides a colour: every syntax token. */
export const STYLE_TOKENS = new Set(TOKEN_GROUPS.find((group) => group.id === "syntax")!.tokens.map((token) => token.name));

/** The tokens version 1 of the file format knew: a file that uses only these still opens in older versions. */
const V1_TOKENS = new Set([
  "--bg", "--panel", "--surface", "--surface-alt", "--popover", "--hover", "--active", "--scrim", "--text", "--text-muted", "--text-faint",
  "--border", "--border-strong", "--focus-ring", "--accent", "--accent-fg", "--accent-soft", "--accent-text", "--selection", "--success",
  "--warning", "--danger", "--danger-fg", "--info", "--run", "--run-fg", "--grid-head", "--grid-line", "--grid-alt", "--grid-sel",
  "--grid-number", "--grid-modified", "--grid-inserted", "--grid-deleted", "--grid-match", "--editor-bg", "--editor-selection",
  "--editor-stmt", "--syntax-keyword", "--syntax-function", "--syntax-type", "--syntax-string", "--syntax-number", "--syntax-comment",
  "--syntax-table", "--syntax-param", "--syntax-punct", "--obj-db", "--obj-schema", "--obj-table", "--obj-view", "--obj-column",
  "--obj-routine", "--obj-key", "--obj-index", "--obj-trigger", "--obj-sequence", "--brand-1", "--brand-2", "--brand-3", "--fx-1", "--fx-2",
  "--fx-3", "--gib-fur", "--gib-fur-shade", "--gib-blush", "--gib-tie",
]);

/**
 * Text/background pairs the contrast checker measures: `min` is what WCAG AA asks (4.5 text, 3 large text and
 * shapes). `under` is the opaque surface a translucent background sits on.
 */
export const CONTRAST_PAIRS: { fg: string; bg: string; label: string; min: number; under?: string }[] = [
  { fg: "--text", bg: "--bg", label: "Texto sobre el fondo", min: 4.5 },
  { fg: "--text", bg: "--surface", label: "Texto sobre la superficie", min: 4.5 },
  { fg: "--text", bg: "--popover", label: "Texto en menús y diálogos", min: 4.5 },
  { fg: "--text-muted", bg: "--panel", label: "Texto secundario en paneles", min: 4.5 },
  { fg: "--text-muted", bg: "--surface", label: "Texto secundario en la superficie", min: 4.5 },
  { fg: "--text-faint", bg: "--panel", label: "Texto tenue en paneles", min: 4.5 },
  { fg: "--text-faint", bg: "--surface", label: "Texto tenue en la superficie", min: 4.5 },
  { fg: "--accent-fg", bg: "--accent", label: "Botón principal", min: 4.5 },
  { fg: "--accent-text", bg: "--surface", label: "Enlaces y texto de acento", min: 4.5 },
  { fg: "--run-fg", bg: "--run", label: "Botón Ejecutar", min: 4.5 },
  { fg: "--danger-fg", bg: "--danger", label: "Botón de peligro", min: 4.5 },
  { fg: "--danger", bg: "--surface", label: "Errores", min: 4.5 },
  { fg: "--success", bg: "--surface", label: "Mensajes correctos", min: 3 },
  { fg: "--warning", bg: "--surface", label: "Avisos", min: 3 },
  { fg: "--text", bg: "--grid-sel", label: "Texto en la selección de la tabla", min: 4.5, under: "--surface" },
  { fg: "--grid-number", bg: "--surface", label: "Números en la tabla", min: 4.5 },
  { fg: "--syntax-keyword", bg: "--editor-bg", label: "Palabras clave", min: 4.5 },
  { fg: "--syntax-string", bg: "--editor-bg", label: "Cadenas", min: 4.5 },
  { fg: "--syntax-comment", bg: "--editor-bg", label: "Comentarios", min: 3 },
  { fg: "--syntax-function", bg: "--editor-bg", label: "Funciones", min: 3 },
  { fg: "--syntax-type", bg: "--editor-bg", label: "Tipos", min: 3 },
  { fg: "--syntax-number", bg: "--editor-bg", label: "Números en el editor", min: 3 },
  { fg: "--syntax-table", bg: "--editor-bg", label: "Tablas en el editor", min: 3 },
  { fg: "--syntax-param", bg: "--editor-bg", label: "Parámetros", min: 3 },
  { fg: "--syntax-operator", bg: "--editor-bg", label: "Operadores", min: 3 },
  { fg: "--syntax-identifier", bg: "--editor-bg", label: "Identificadores", min: 4.5 },
  { fg: "--editor-fg", bg: "--editor-bg", label: "Texto del editor", min: 4.5 },
  { fg: "--editor-gutter-fg", bg: "--editor-gutter-bg", label: "Números de línea", min: 3 },
  { fg: "--editor-tooltip-fg", bg: "--editor-tooltip-bg", label: "Autocompletado y avisos", min: 4.5 },
  { fg: "--editor-completion-detail", bg: "--editor-tooltip-bg", label: "Detalle de las sugerencias", min: 3 },
  { fg: "--grid-fg", bg: "--grid-bg", label: "Texto de la tabla", min: 4.5 },
  { fg: "--grid-head-fg", bg: "--grid-head", label: "Cabecera de la tabla", min: 4.5 },
  { fg: "--grid-null", bg: "--grid-bg", label: "NULL en la tabla", min: 3 },
  { fg: "--grid-date", bg: "--grid-bg", label: "Fechas en la tabla", min: 4.5 },
  { fg: "--border-strong", bg: "--surface", label: "Borde de los campos", min: 1.5 },
];

export const FONT_STACK_UI = '"Inter", "Segoe UI Variable", system-ui, sans-serif';
export const FONT_STACK_MONO = '"JetBrains Mono", ui-monospace, Consolas, monospace';

/** Fonts offered in the editor's lists (any installed font can be typed in). */
export const UI_FONTS = ["Inter", "Segoe UI Variable", "Segoe UI", "Source Serif 4", "Arial", "Verdana", "Tahoma", "Georgia"];
export const EDITOR_FONTS = ["JetBrains Mono", "Cascadia Code", "Cascadia Mono", "Consolas", "Fira Code", "Source Code Pro", "Courier New"];

export const SHADOWS: { id: ShadowLevel; label: string }[] = [
  { id: "base", label: "Las del tema base" },
  { id: "none", label: "Sin sombras" },
  { id: "soft", label: "Suaves" },
  { id: "strong", label: "Marcadas" },
];

export const MOTION_SPEEDS: { value: number; label: string }[] = [
  { value: 0.5, label: "Muy rápidas" },
  { value: 0.75, label: "Rápidas" },
  { value: 1, label: "Normales" },
  { value: 1.5, label: "Pausadas" },
  { value: 2, label: "Lentas" },
];

export const RADIUS_RANGE = { min: 0, max: 16 } as const;
export const ROW_RANGE = { min: 20, max: 34 } as const;

/** A theme like `base`, nothing changed yet. */
export function blankTheme(id: string, name: string, base: BuiltinTheme): CustomTheme {
  return { id, name, base, colors: {}, uiFont: "", editorFont: "", radius: null, rowHeight: null, shadow: "base", motionScale: 1, flair: {}, styles: {}, editor: {}, author: "", description: "" };
}

export function newThemeId(now = Date.now(), random = Math.random()): string {
  return `t${now.toString(36)}${Math.floor(random * 36 ** 4).toString(36).padStart(4, "0")}`;
}

/** `name`, or `name (2)`, `name (3)`… so that no two themes share a name (case aside). */
export function uniqueThemeName(name: string, taken: string[]): string {
  const used = new Set(taken.map((item) => item.trim().toLowerCase()));
  const clean = name.trim() || "Tema";
  if (!used.has(clean.toLowerCase())) return clean;
  const stem = clean.replace(/\s\(\d+\)$/, "");
  for (let n = 2; ; n++) {
    const candidate = `${stem} (${n})`;
    if (!used.has(candidate.toLowerCase())) return candidate;
  }
}

/** A copy of `theme` with a new id and a free name ("… (copia)"). */
export function duplicateTheme(theme: CustomTheme, id: string, taken: string[]): CustomTheme {
  return {
    ...theme,
    id,
    colors: { ...theme.colors },
    flair: compactFlair(theme.flair),
    styles: Object.fromEntries(Object.entries(theme.styles ?? {}).map(([name, style]) => [name, { ...style }])),
    editor: { ...(theme.editor ?? {}) },
    name: uniqueThemeName(`${theme.name} (copia)`, taken),
  };
}

/**
 * A colour a theme may set: hex, rgb()/rgba(), hsl()/hsla(), color-mix() of those and var(), or a CSS colour name.
 * Never anything that loads something (url(), image-set()…) or breaks out of the declaration.
 */
export function isSafeColor(value: string): boolean {
  const text = value.trim();
  if (!text || text.length > 160) return false;
  if (!/^[#a-zA-Z0-9\s(),.%/+-]+$/.test(text)) return false;
  if (/url|image|expression|attr|env\(/i.test(text)) return false;
  const fns = [...text.matchAll(/([a-zA-Z-]+)\(/g)].map((m) => m[1].toLowerCase());
  const allowed = new Set(["rgb", "rgba", "hsl", "hsla", "color-mix", "var", "color", "oklch", "oklab", "lab", "lch", "hwb"]);
  if (fns.some((fn) => !allowed.has(fn))) return false;
  if (/var\(/i.test(text) && ![...text.matchAll(/var\(\s*([^)\s,]+)/gi)].every((m) => /^--[\w-]+$/.test(m[1]))) return false;
  let depth = 0;
  for (const ch of text) {
    if (ch === "(") depth++;
    if (ch === ")" && --depth < 0) return false;
  }
  return depth === 0;
}

/** A font family name a theme may set (letters, digits, spaces and a few signs; quotes are added when applied). */
export function isSafeFont(value: string): boolean {
  const text = value.trim();
  return text.length > 0 && text.length <= 80 && /^[\p{L}\p{N} _.-]+$/u.test(text);
}

const clampNumber = (value: unknown, min: number, max: number): number | null =>
  typeof value === "number" && Number.isFinite(value) ? Math.min(max, Math.max(min, Math.round(value))) : null;

const CONTROL = /[\u0000-\u0008\u000b-\u001f\u007f]/;
const AUTHOR_MAX = 60;
const DESCRIPTION_MAX = 300;

/** A theme's author or description as kept: trimmed, cut to size, no control characters (newlines kept in a description). */
function cleanText(value: unknown, max: number, multiline: boolean): string {
  if (typeof value !== "string") return "";
  const text = value.replace(multiline ? /[\u0000-\u0008\u000b-\u001f\u007f]/g : /[\u0000-\u001f\u007f]/g, " ").trim();
  return text.slice(0, max);
}

/** Bold/italic/underline a theme may keep: syntax tokens only, booleans only, and only what differs from the base. */
export function sanitizeStyles(value: unknown): Record<string, TextStyle> {
  const out: Record<string, TextStyle> = {};
  if (!value || typeof value !== "object" || Array.isArray(value)) return out;
  for (const name of Object.getOwnPropertyNames(value)) {
    if (!STYLE_TOKENS.has(name)) continue;
    const raw = (value as Record<string, unknown>)[name];
    if (!raw || typeof raw !== "object") continue;
    const style: TextStyle = {};
    for (const { key } of TEXT_STYLES) {
      const flag = (raw as Record<string, unknown>)[key];
      if (typeof flag === "boolean" && flag !== baseStyle(name)[key]) style[key] = flag;
    }
    if (Object.keys(style).length) out[name] = style;
  }
  return out;
}

/** How a syntax token looks in the base themes (every flag set). */
export function baseStyle(name: string): Required<TextStyle> {
  return { bold: false, italic: false, underline: false, ...STYLE_DEFAULTS[name] };
}

const stepped = (value: number, min: number, max: number, step: number) => +(Math.round(Math.min(max, Math.max(min, value)) / step) * step).toFixed(2);

/** The editor metrics a theme may keep, each clamped to its range and step. */
export function sanitizeEditorMetrics(value: unknown): EditorMetrics {
  const out: EditorMetrics = {};
  if (!value || typeof value !== "object" || Array.isArray(value)) return out;
  const raw = value as Record<string, unknown>;
  for (const metric of EDITOR_METRICS) {
    const number = raw[metric.key];
    if (typeof number === "number" && Number.isFinite(number)) out[metric.key] = stepped(number, metric.min, metric.max, metric.step);
  }
  if (typeof raw.ligatures === "boolean") out.ligatures = raw.ligatures;
  return out;
}

/** A theme read from settings.json or from a file, with every field checked; null when it is not one. */
export function sanitizeTheme(value: unknown, id?: string): CustomTheme | null {
  if (!value || typeof value !== "object") return null;
  const raw = value as Record<string, unknown>;
  const base = BUILTIN_THEMES.some((item) => item.id === raw.base) ? (raw.base as BuiltinTheme) : null;
  if (!base) return null;
  const colors: Record<string, string> = {};
  if (raw.colors && typeof raw.colors === "object") {
    for (const [name, color] of Object.entries(raw.colors as Record<string, unknown>)) {
      if (ALL_TOKENS.has(name) && typeof color === "string" && isSafeColor(color)) colors[name] = color.trim();
    }
  }
  const fonts = (raw.fonts && typeof raw.fonts === "object" ? raw.fonts : raw) as Record<string, unknown>;
  const font = (v: unknown) => (typeof v === "string" && isSafeFont(v) ? v.trim() : "");
  const shadow = SHADOWS.some((item) => item.id === raw.shadow) ? (raw.shadow as ShadowLevel) : "base";
  const speed = typeof raw.motionScale === "number" && Number.isFinite(raw.motionScale) ? Math.min(2, Math.max(0.5, raw.motionScale)) : 1;
  const themeId = id ?? (typeof raw.id === "string" && /^[\w-]{1,40}$/.test(raw.id) ? raw.id : "");
  if (!themeId) return null;
  const name = typeof raw.name === "string" && raw.name.trim() ? raw.name.trim().slice(0, 60) : "Tema sin nombre";
  return {
    id: themeId,
    name,
    base,
    colors,
    uiFont: font(fonts.uiFont ?? fonts.ui),
    editorFont: font(fonts.editorFont ?? fonts.editor),
    radius: clampNumber(raw.radius, RADIUS_RANGE.min, RADIUS_RANGE.max),
    rowHeight: clampNumber(raw.rowHeight, ROW_RANGE.min, ROW_RANGE.max),
    shadow,
    motionScale: speed,
    flair: compactFlair(sanitizeFlair(raw.flair)),
    styles: sanitizeStyles(raw.styles),
    editor: sanitizeEditorMetrics(raw.editor),
    author: cleanText(raw.author, AUTHOR_MAX, false),
    description: cleanText(raw.description, DESCRIPTION_MAX, true),
  };
}

/** The themes kept in settings.json, the damaged ones left out. */
export function readCustomThemes(value: unknown): CustomTheme[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const out: CustomTheme[] = [];
  for (const item of value) {
    const theme = sanitizeTheme(item);
    if (theme && !seen.has(theme.id)) {
      seen.add(theme.id);
      out.push(theme);
    }
  }
  return out;
}

const FILE_KIND = "celer-theme";
/** The newest file format this version reads: 2 added syntax styles, editor metrics and the editor/grid tokens. */
const FILE_VERSION = 2;

/**
 * The flair version 1 files carried (Celer 2.7–2.8: these loaders, riders and caption sets). Anything else (the new
 * styles, speeds, colours and sizes, the Gib outfit by slot, the app icon choices) makes older versions refuse the
 * whole file as invalid, so it needs version 2, which they decline as made by a newer version.
 */
const V1_FLAIR: Record<string, readonly string[]> = {
  loader: ["classic", "elegant", "retro"],
  rider: ["none", "mustache", "rocket", "duck", "invader"],
  splash: ["classic", "gentleman", "geek", "retro"],
};

/** Whether a theme needs version 2 of the format (otherwise it is written as version 1, which older Celer reads). */
function needsV2(theme: CustomTheme): boolean {
  return (
    Object.keys(theme.colors).some((name) => !V1_TOKENS.has(name)) ||
    Object.keys(theme.styles ?? {}).length > 0 ||
    Object.keys(theme.editor ?? {}).length > 0 ||
    Object.entries(compactFlair(theme.flair)).some(([key, value]) => !V1_FLAIR[key]?.includes(value as string))
  );
}

/** The JSON file a theme is exported as (shareable: no id, the importer gives it a new one). */
export function exportThemeJson(theme: CustomTheme): string {
  const styles = sanitizeStyles(theme.styles);
  const editor = sanitizeEditorMetrics(theme.editor);
  const file = {
    kind: FILE_KIND,
    version: needsV2(theme) ? 2 : 1,
    name: theme.name,
    ...(theme.author?.trim() ? { author: theme.author.trim() } : {}),
    ...(theme.description?.trim() ? { description: theme.description.trim() } : {}),
    base: theme.base,
    colors: Object.fromEntries(Object.entries(theme.colors).sort(([a], [b]) => a.localeCompare(b))),
    fonts: { ui: theme.uiFont, editor: theme.editorFont },
    radius: theme.radius,
    rowHeight: theme.rowHeight,
    shadow: theme.shadow,
    motionScale: theme.motionScale,
    // Only when the theme changes any: files of themes without flair stay as older versions wrote them.
    ...(Object.keys(compactFlair(theme.flair)).length ? { flair: compactFlair(theme.flair) } : {}),
    ...(Object.keys(styles).length ? { styles: Object.fromEntries(Object.entries(styles).sort(([a], [b]) => a.localeCompare(b))) } : {}),
    ...(Object.keys(editor).length ? { editor } : {}),
  };
  return `${JSON.stringify(file, null, 2)}\n`;
}

/** A theme from an exported file, with a new id and a name no other theme has. Throws with the reason. */
export function importThemeJson(text: string, id: string, taken: string[]): CustomTheme {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    throw new Error("El fichero no es JSON válido");
  }
  const fatal = themeFileFatal(raw);
  if (fatal) throw new Error(fatal);
  const theme = sanitizeTheme(raw, id)!;
  const problems = themeFileProblems(raw as Record<string, unknown>);
  if (problems.length) throw new Error(`El tema tiene valores no válidos y no se importa: ${problems.join("; ")}`);
  return { ...theme, name: uniqueThemeName(theme.name, taken) };
}

/**
 * Why a parsed file cannot be a theme at all (not a Celer theme, made by a newer version, no valid base), or null.
 * The importer, dev/theme-validate.ts and the community themes share it with themeFileProblems().
 */
export function themeFileFatal(raw: unknown): string | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw) || (raw as { kind?: unknown }).kind !== FILE_KIND) return "El fichero no es un tema de Celer";
  const version = (raw as { version?: unknown }).version;
  if (typeof version === "number" && version > FILE_VERSION) return "El tema se hizo con una versión más nueva de Celer";
  if (!sanitizeTheme(raw, "check")) return "El tema no indica un tema base válido";
  return null;
}

/** File names a theme may point at in its folder (themes/community/<slug>/): images only. */
export const THEME_ASSET_RE = /^(?:\.\/)?([\w-][\w.-]{0,79}\.(?:png|jpe?g|webp|svg))$/i;

/**
 * `raw` with every string that names one of the theme's own files ("fondo.png", "./fondo.png") replaced by the URL
 * the build gave that file (`urls`: file name → URL). Other values are left as they are.
 */
export function resolveThemeAssets(raw: unknown, urls: Record<string, string>): unknown {
  if (typeof raw === "string") {
    const name = THEME_ASSET_RE.exec(raw.trim())?.[1];
    return name && Object.prototype.hasOwnProperty.call(urls, name) ? urls[name] : raw;
  }
  if (Array.isArray(raw)) return raw.map((item) => resolveThemeAssets(item, urls));
  if (raw && typeof raw === "object") {
    return Object.fromEntries(Object.entries(raw as Record<string, unknown>).map(([key, value]) => [key, resolveThemeAssets(value, urls)]));
  }
  return raw;
}

/** The file names a theme points at (strings that look like one of its own images), to check that they exist. */
export function themeAssetRefs(raw: unknown, out = new Set<string>()): Set<string> {
  if (typeof raw === "string") {
    const name = THEME_ASSET_RE.exec(raw.trim())?.[1];
    if (name) out.add(name);
  } else if (Array.isArray(raw)) raw.forEach((item) => themeAssetRefs(item, out));
  else if (raw && typeof raw === "object") Object.values(raw as Record<string, unknown>).forEach((item) => themeAssetRefs(item, out));
  return out;
}

/** A slug is a community theme's folder name: lowercase letters, digits and dashes (its id is "community-<slug>"). */
export const COMMUNITY_SLUG_RE = /^[a-z0-9](?:[a-z0-9-]{0,28}[a-z0-9])?$/;

/**
 * A community theme from its folder's file: checked like an import (fatal reasons and problems), its own images
 * resolved to `urls`. Throws with the reasons; an accepted theme never does (dev/community-themes-check.ts).
 */
export function communityTheme(slug: string, raw: unknown, urls: Record<string, string> = {}): CustomTheme {
  if (!COMMUNITY_SLUG_RE.test(slug)) throw new Error(`carpeta ${slug}: nombre no válido`);
  const fatal = themeFileFatal(raw);
  if (fatal) throw new Error(fatal);
  const problems = themeFileProblems(raw as Record<string, unknown>);
  if (problems.length) throw new Error(problems.join("; "));
  return sanitizeTheme(resolveThemeAssets(raw, urls), `${COMMUNITY_ID_PREFIX}${slug}`)!;
}

/**
 * What an imported file sets that a theme cannot have: a colour that is not a plain colour (url(), expression()…)
 * or names an unknown token, a font that is not a plain family name, numbers out of range. A file Celer exported
 * never has any; one that does is refused as a whole instead of being imported with parts silently dropped.
 */
export function themeFileProblems(raw: Record<string, unknown>): string[] {
  const problems: string[] = [];
  const short = (value: unknown) => {
    const text = typeof value === "string" ? value : (JSON.stringify(value) ?? String(value));
    return text.length > 40 ? `${text.slice(0, 40)}…` : text;
  };
  if (raw.name !== undefined && (typeof raw.name !== "string" || raw.name.length > 60 || /[\u0000-\u001f\u007f]/.test(raw.name))) {
    problems.push("nombre no válido");
  }
  if (raw.colors !== undefined) {
    if (!raw.colors || typeof raw.colors !== "object" || Array.isArray(raw.colors)) problems.push("colores no válidos");
    else {
      for (const name of Object.getOwnPropertyNames(raw.colors)) {
        const color = (raw.colors as Record<string, unknown>)[name];
        if (!ALL_TOKENS.has(name)) problems.push(`color desconocido ${short(name)}`);
        else if (typeof color !== "string" || !isSafeColor(color)) problems.push(`${name}: ${short(color)} no es un color`);
      }
    }
  }
  if (raw.fonts !== undefined) {
    if (!raw.fonts || typeof raw.fonts !== "object" || Array.isArray(raw.fonts)) problems.push("fuentes no válidas");
    else {
      for (const [key, label] of [["ui", "fuente de la interfaz"], ["editor", "fuente del editor"]] as const) {
        const font = (raw.fonts as Record<string, unknown>)[key];
        if (font !== undefined && font !== "" && (typeof font !== "string" || !isSafeFont(font))) problems.push(`${label} no válida`);
      }
    }
  }
  const inRange = (key: string, label: string, min: number, max: number, integer: boolean, nullable: boolean) => {
    const value = raw[key];
    if (value === undefined || (nullable && value === null)) return;
    if (typeof value !== "number" || !Number.isFinite(value) || value < min || value > max || (integer && !Number.isInteger(value))) {
      problems.push(`${label} ${short(value)} fuera de ${min}–${max}`);
    }
  };
  for (const [key, label, max, multiline] of [["author", "autor", AUTHOR_MAX, false], ["description", "descripción", DESCRIPTION_MAX, true]] as const) {
    const text = raw[key];
    if (text === undefined) continue;
    if (typeof text !== "string" || text.length > max || (multiline ? CONTROL.test(text) : /[\u0000-\u001f\u007f]/.test(text))) problems.push(`${label} no válido`);
  }
  if (raw.styles !== undefined) {
    if (!raw.styles || typeof raw.styles !== "object" || Array.isArray(raw.styles)) problems.push("estilos de texto no válidos");
    else {
      for (const name of Object.getOwnPropertyNames(raw.styles)) {
        const style = (raw.styles as Record<string, unknown>)[name];
        if (!STYLE_TOKENS.has(name)) problems.push(`estilo de texto desconocido ${short(name)}`);
        else if (!style || typeof style !== "object" || Array.isArray(style)) problems.push(`${name}: estilo no válido`);
        else {
          for (const key of Object.getOwnPropertyNames(style)) {
            if (!TEXT_STYLES.some((item) => item.key === key) || typeof (style as Record<string, unknown>)[key] !== "boolean") problems.push(`${name}: ${short(key)} no válido`);
          }
        }
      }
    }
  }
  if (raw.editor !== undefined) {
    if (!raw.editor || typeof raw.editor !== "object" || Array.isArray(raw.editor)) problems.push("ajustes del editor no válidos");
    else {
      const editor = raw.editor as Record<string, unknown>;
      for (const key of Object.getOwnPropertyNames(editor)) {
        const metric = EDITOR_METRICS.find((item) => item.key === key);
        const value = editor[key];
        if (key === "ligatures") {
          if (typeof value !== "boolean") problems.push("ligaduras no válidas");
        } else if (!metric) problems.push(`ajuste del editor desconocido ${short(key)}`);
        else if (typeof value !== "number" || !Number.isFinite(value) || value < metric.min || value > metric.max) {
          problems.push(`${metric.label.toLowerCase()} ${short(value)} fuera de ${metric.min}–${metric.max}`);
        }
      }
    }
  }
  inRange("radius", "radio", RADIUS_RANGE.min, RADIUS_RANGE.max, true, true);
  inRange("rowHeight", "alto de fila", ROW_RANGE.min, ROW_RANGE.max, true, true);
  inRange("motionScale", "velocidad de animación", 0.5, 2, false, false);
  if (raw.shadow !== undefined && !SHADOWS.some((item) => item.id === raw.shadow)) problems.push(`sombras ${short(raw.shadow)} no válidas`);
  problems.push(...flairProblems(raw.flair));
  return problems;
}

const SHADOW_VALUES: Record<Exclude<ShadowLevel, "base">, { md: string; lg: string }> = {
  none: { md: "none", lg: "none" },
  soft: { md: "0 4px 12px rgb(0 0 0 / 0.14)", lg: "0 10px 28px rgb(0 0 0 / 0.2), 0 1px 3px rgb(0 0 0 / 0.12)" },
  strong: { md: "0 10px 30px rgb(0 0 0 / 0.5)", lg: "0 24px 64px rgb(0 0 0 / 0.6), 0 2px 8px rgb(0 0 0 / 0.4)" },
};

const quoted = (font: string) => `"${font.replace(/["\\]/g, "")}"`;

/**
 * The custom properties a theme sets on <html>, over its base theme: its colours, then what its fonts, radius,
 * row height, shadows and speed come to. `accent` is the user's accent (Ajustes) when the theme sets none.
 */
export function themeVars(theme: CustomTheme): Record<string, string> {
  const vars: Record<string, string> = {};
  for (const [name, color] of Object.entries(theme.colors)) if (ALL_TOKENS.has(name) && isSafeColor(color)) vars[name] = color;
  if (theme.uiFont && isSafeFont(theme.uiFont)) vars["--sans"] = `${quoted(theme.uiFont)}, ${FONT_STACK_UI}`;
  if (theme.editorFont && isSafeFont(theme.editorFont)) vars["--mono"] = `${quoted(theme.editorFont)}, ${FONT_STACK_MONO}`;
  if (theme.radius !== null) Object.assign(vars, radiusVars(theme.radius));
  if (theme.rowHeight !== null) {
    vars["--row-h"] = `${theme.rowHeight}px`;
    vars["--bar-h"] = `${theme.rowHeight + 14}px`;
  }
  if (theme.shadow !== "base") {
    vars["--shadow-md"] = SHADOW_VALUES[theme.shadow].md;
    vars["--shadow-lg"] = SHADOW_VALUES[theme.shadow].lg;
  }
  if (theme.motionScale !== 1) vars["--motion-scale"] = String(theme.motionScale);
  Object.assign(vars, styleVars(theme.styles ?? {}), editorVars(theme.editor ?? {}));
  return vars;
}

/** The text-style properties of the syntax tokens a theme changes (read by src/editorTheme.ts). */
export function styleVars(styles: Record<string, TextStyle>): Record<string, string> {
  const vars: Record<string, string> = {};
  for (const [name, style] of Object.entries(styles)) {
    if (!STYLE_TOKENS.has(name) || !style) continue;
    if (typeof style.bold === "boolean") vars[`${name}-weight`] = style.bold ? "700" : "400";
    if (typeof style.italic === "boolean") vars[`${name}-style`] = style.italic ? "italic" : "normal";
    if (typeof style.underline === "boolean") vars[`${name}-decoration`] = style.underline ? "underline" : "none";
  }
  return vars;
}

/** The editor metrics a theme fixes, as the properties src/editorTheme.ts reads. */
export function editorVars(editor: EditorMetrics): Record<string, string> {
  const clean = sanitizeEditorMetrics(editor);
  const vars: Record<string, string> = {};
  if (clean.fontSize !== undefined) vars["--editor-font-size"] = `${clean.fontSize}px`;
  if (clean.lineHeight !== undefined) vars["--editor-line-height"] = String(clean.lineHeight);
  if (clean.letterSpacing !== undefined) vars["--editor-letter-spacing"] = `${clean.letterSpacing}px`;
  if (clean.ligatures !== undefined) vars["--editor-ligatures"] = clean.ligatures ? "normal" : "none";
  if (clean.cursorWidth !== undefined) vars["--editor-cursor-width"] = `${clean.cursorWidth}px`;
  return vars;
}

/** The radius tokens for a main radius (--radius-md): the small and large ones keep their proportion. */
export function radiusVars(md: number): Record<string, string> {
  const px = (n: number) => `${Math.round(n)}px`;
  return { "--radius-xs": px(md * 0.5), "--radius-sm": px(md * 0.65), "--radius-md": px(md), "--radius-lg": px(md * 1.5), "--radius-xl": px(md * 1.75) };
}

/** Every property themeVars() may set: they are cleared before another theme is applied. */
export const THEME_PROPERTIES = [
  ...ALL_TOKENS,
  ...[...STYLE_TOKENS].flatMap((name) => [`${name}-weight`, `${name}-style`, `${name}-decoration`]),
  "--sans", "--mono", "--radius-xs", "--radius-sm", "--radius-md", "--radius-lg", "--radius-xl", "--row-h", "--bar-h", "--shadow-md", "--shadow-lg", "--motion-scale",
  "--editor-font-size", "--editor-line-height", "--editor-letter-spacing", "--editor-ligatures", "--editor-cursor-width",
];

/**
 * What a theme choice comes to: "system" takes the theme chosen for the system's light or dark mode, a custom
 * theme brings its base, and one that no longer exists falls back to Celer Oscuro / Claro.
 */
export function resolveTheme(
  choice: string,
  options: { systemDark: boolean; lightChoice: string; darkChoice: string; themes: CustomTheme[] },
): { base: BuiltinTheme; custom: CustomTheme | null; id: string } {
  let id = choice;
  if (id === "system") id = options.systemDark ? options.darkChoice : options.lightChoice;
  if (id === "system") id = options.systemDark ? "dark" : "light";
  if (id.startsWith(CUSTOM_PREFIX)) {
    const custom = [...options.themes, ...communityList].find((theme) => `${CUSTOM_PREFIX}${theme.id}` === id);
    if (custom) return { base: custom.base, custom, id };
    id = options.systemDark ? "dark" : "light";
  }
  const builtin = builtinTheme(id);
  const base = (builtin?.id ?? "dark") as BuiltinTheme;
  return { base, custom: null, id: base };
}

export function isLightBase(base: BuiltinTheme): boolean {
  return builtinTheme(base)?.light ?? false;
}

/** The flair overrides a built-in theme brings (none for most). */
export function builtinFlair(base: BuiltinTheme): FlairOverrides {
  return builtinTheme(base)?.flair ?? {};
}

/** The colours of a theme that changed against what the editor read for its base (to keep only the overrides). */
export function changedColors(edited: Record<string, string>, base: Record<string, string>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [name, value] of Object.entries(edited)) {
    if (ALL_TOKENS.has(name) && value.trim() && value.trim().toLowerCase() !== (base[name] ?? "").trim().toLowerCase()) out[name] = value.trim();
  }
  return out;
}

/** Celer's own accent (defaultSettings.accent): the one a built-in theme without an accent of its own shows. */
const CELER_ACCENT = "#D97757";

/**
 * The colours a theme really changes. A new theme carries its base's accent (ThemeEditor, so that it travels with
 * the file): that one alone is not a change of the theme's own.
 */
/** Whether a theme sets this colour token to something of its own: a new theme's accent equal to its base's is not. */
export function isOwnColor(theme: CustomTheme, name: string): boolean {
  const value = theme.colors[name];
  if (!value) return false;
  return name !== "--accent" || value.trim().toLowerCase() !== (builtinTheme(theme.base)?.accent ?? CELER_ACCENT).toLowerCase();
}

function ownColors(theme: CustomTheme): string[] {
  return Object.keys(theme.colors).filter((name) => isOwnColor(theme, name));
}

/** How many things a theme changes against its base (colours, text styles, editor metrics, fonts, shape, flair). */
export function themeChangeCount(theme: CustomTheme): number {
  return (
    ownColors(theme).length +
    Object.keys(theme.styles ?? {}).length +
    Object.keys(theme.editor ?? {}).length +
    Object.keys(compactFlair(theme.flair)).length +
    [theme.uiFont, theme.editorFont].filter(Boolean).length +
    [theme.radius, theme.rowHeight].filter((value) => value !== null).length +
    (theme.shadow !== "base" ? 1 : 0) +
    (theme.motionScale !== 1 ? 1 : 0)
  );
}

/** The GitHub form a theme is proposed through (.github/ISSUE_TEMPLATE/theme_submission.yml, field ids below). */
export const THEME_SUBMISSION_URL = "https://github.com/e-omunoz/celer/issues/new";

/** What keeps a theme from being proposed to the project (empty when it can be). */
export function themeProposalProblems(theme: CustomTheme): string[] {
  const problems: string[] = [];
  const name = theme.name.trim();
  if (!name || /^(mi tema|tema sin nombre|tema)( \(\d+\))?$/i.test(name)) problems.push("Ponle al tema un nombre propio (no «Mi tema»).");
  if (!themeChangeCount(theme)) problems.push("El tema no cambia nada de su tema base.");
  problems.push(...themeFileProblems(JSON.parse(exportThemeJson(theme)) as Record<string, unknown>));
  return problems;
}

/** A one-line summary of a theme for the proposal's description when it has none of its own. */
export function themeSummary(theme: CustomTheme): string {
  const base = builtinTheme(theme.base)?.label ?? theme.base;
  const colors = ownColors(theme).length;
  const parts = [`Basado en «${base}»`, colors === 1 ? "1 color cambiado" : `${colors} colores cambiados`];
  if (Object.keys(theme.styles ?? {}).length) parts.push("estilos de sintaxis propios");
  if (Object.keys(theme.editor ?? {}).length) parts.push("tipografía del editor propia");
  if (Object.keys(compactFlair(theme.flair)).length) parts.push("con su propio estilo (cargadores, Gib…)");
  return `${parts.join(", ")}.`;
}

/**
 * The prefilled GitHub issue form for proposing `theme` (the JSON itself goes through the clipboard: it does not
 * fit in a URL). Field ids: name, author, description (theme_json and assets are filled in by hand).
 */
export function themeSubmissionUrl(theme: CustomTheme): string {
  const params: [string, string][] = [
    ["template", "theme_submission.yml"],
    ["labels", "theme-submission"],
    ["title", `Tema: ${theme.name.trim()}`],
    ["name", theme.name.trim()],
  ];
  if (theme.author?.trim()) params.push(["author", theme.author.trim()]);
  params.push(["description", theme.description?.trim() || themeSummary(theme)]);
  return `${THEME_SUBMISSION_URL}?${params.map(([key, value]) => `${key}=${encodeURIComponent(value)}`).join("&")}`;
}