// Theme flair: what a theme brings besides its colours — how the loaders move, what rides the progress bars, the
// start-up captions, what Gib wears and whether the app icon takes the logo colours. Every option is an entry in a
// registry below: adding a loader style, a rider or a caption set is one entry here (plus its CSS rules or drawing),
// and the theme editor, the import checks and the settings pick it up from the registry. Built-in themes declare their
// flair in themes.ts (BUILTIN_THEMES); a custom theme keeps only what it overrides. Pure logic: no DOM here, so
// dev/flair-check.ts tests it without the app; state.ts (applyTheme) puts the result on the document root.

import { mergeThemeOutfit, sanitizeThemeOutfit, themeOutfitValid, type GibThemeOutfit } from "./gib/accessories.ts";

/** Loader styles: CSS rules under `:root[data-loader="<id>"]` (App.css, "Theme flair"). "classic" has none. */
export const LOADER_STYLES = [
  { id: "classic", label: "Clásicos" },
  { id: "elegant", label: "Elegantes (brillo y latido)" },
  { id: "retro", label: "Retro de 8 bits" },
] as const;
export type LoaderStyle = (typeof LOADER_STYLES)[number]["id"];

/**
 * Riders: a small drawing that rides the progress bars and leads the start-up caption, painted in --fx-1 through a
 * CSS mask (so it takes the theme's colours). `box` is the SVG viewBox, `d` one or more filled paths.
 */
export const RIDERS = [
  { id: "none", label: "Ninguno", box: "", d: [] as string[] },
  {
    id: "mustache",
    label: "Bigote",
    box: "67 106 66 18",
    d: ["M100 116C94 111 86 112 80 117C76 120 71 120 70 115C69 111 73 109 75 112C73 114 75 117 79 115C85 111 93 116 100 121C107 116 115 111 121 115C125 117 127 114 125 112C127 109 131 111 130 115C129 120 124 120 120 117C114 112 106 111 100 116z"],
  },
  {
    id: "rocket",
    label: "Cohete",
    box: "0 0 40 16",
    d: ["M8 4h18c6 0 10 2 13 4c-3 2-7 4-13 4H8z", "M10 4L5 0h8l5 4zM10 12l-5 4h8l5-4z", "M0 6h7v4H0z"],
  },
  {
    id: "duck",
    label: "Patito de goma",
    box: "0 0 32 24",
    d: ["M21 2a6 6 0 0 1 5.6 8.2L31 12l-4.6 1.6A6 6 0 0 1 22 15c4 1 6 3 6 5c0 2-3 4-12 4S2 22 2 17c0-3 3-4 6-4c3 0 5 1 8 1c-1-1-1.5-2.4-1.5-4A6 6 0 0 1 21 2z"],
  },
  {
    id: "invader",
    label: "Marciano pixelado",
    box: "0 0 11 8",
    d: ["M2 0h1v1h1v1h3V1h1V0h1v1H8v1h1v1h1v1h1v3h-1V5H9v2H8v1H6V7h1V6H4v1h1v1H3V7H2V5H1v2H0V4h1V3h1V2h1V1H2z M3 3v1h1V3zM7 3v1h1V3z"],
  },
] as const;
export type RiderId = (typeof RIDERS)[number]["id"];

/** Start-up captions: shown in turn while the workspace loads, then `done`. "classic" keeps Celer's own. */
export const SPLASH_SETS = [
  { id: "classic", label: "Las de Celer", lines: ["Preparando tu espacio de trabajo…"], done: "¡Listo!" },
  {
    id: "gentleman",
    label: "De caballero",
    lines: ["Atusándome el bigote…", "Planchando la corbata…", "Abrochándome los gemelos…", "Sacando brillo a los zapatos…", "Sirviendo el SQL con clase…", "Peinándome con gomina…"],
    done: "¡Listo, caballero!",
  },
  {
    id: "geek",
    label: "Frikis",
    lines: [
      "Buscando el punto y coma perdido…",
      "Haciendo SELECT * FROM universo…",
      "Explicándole el bug al patito de goma…",
      "Reindexando la Matrix…",
      "Calculando la respuesta: 42…",
      "Quitando el WHERE 1 = 1…",
      "Desenredando un JOIN cartesiano…",
    ],
    done: "¡Compilado a la primera!",
  },
  {
    id: "retro",
    label: "Recreativa",
    lines: ["INSERT COIN…", "Cargando nivel 1…", "Soplando el cartucho…", "Esperando al jugador 2…", "Rebobinando la cinta…"],
    done: "READY PLAYER ONE",
  },
] as const;
export type SplashSetId = (typeof SPLASH_SETS)[number]["id"];

export interface ThemeFlair {
  loader: LoaderStyle;
  rider: RiderId;
  splash: SplashSetId;
  /**
   * What the theme puts on Gib, per body slot (src/gib/accessories.ts). The user's own choice for a slot wins unless it
   * is «Del tema» (Ajustes › Apariencia › Gib); a custom theme overrides its base slot by slot.
   */
  gib: GibThemeOutfit;
  /** The window and browser-tab icon take the logo colours (--brand-1..3) instead of the regular Ember ones. */
  appIcon: boolean;
}

/** What a custom theme changes against its base: only the fields it sets. */
export type FlairOverrides = Partial<ThemeFlair>;

export const DEFAULT_FLAIR: ThemeFlair = { loader: "classic", rider: "none", splash: "classic", gib: {}, appIcon: false };

const isId = <T extends readonly { id: string }[]>(list: T, value: unknown): value is T[number]["id"] =>
  typeof value === "string" && list.some((item) => item.id === value);

/** The flair a theme shows: the defaults, then what its base theme brings, then what the custom theme overrides. */
export function resolveFlair(base: FlairOverrides | undefined, own: FlairOverrides | undefined): ThemeFlair {
  const from = clean(base);
  const mine = clean(own);
  return { ...DEFAULT_FLAIR, ...from, ...mine, gib: mergeThemeOutfit(from.gib, mine.gib) };
}

/** Only the known fields with valid values (settings.json or a theme file edited by hand), the rest left out. */
export function sanitizeFlair(value: unknown): FlairOverrides {
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  const raw = value as Record<string, unknown>;
  const out: FlairOverrides = {};
  if (isId(LOADER_STYLES, raw.loader)) out.loader = raw.loader;
  if (isId(RIDERS, raw.rider)) out.rider = raw.rider;
  if (isId(SPLASH_SETS, raw.splash)) out.splash = raw.splash;
  // Up to v2.8 a list of accessories; now one per slot (sanitizeThemeOutfit reads both).
  const gib = sanitizeThemeOutfit(raw.gib);
  if (gib) out.gib = gib;
  if (typeof raw.appIcon === "boolean") out.appIcon = raw.appIcon;
  return out;
}

function clean(value: FlairOverrides | undefined): FlairOverrides {
  return value ? sanitizeFlair(value) : {};
}

/** What a theme file's flair has that a theme cannot (an unknown loader, rider…): the import refuses it whole. */
export function flairProblems(value: unknown): string[] {
  if (value === undefined) return [];
  if (!value || typeof value !== "object" || Array.isArray(value)) return ["estilo no válido"];
  const raw = value as Record<string, unknown>;
  const problems: string[] = [];
  const known = new Set(["loader", "rider", "splash", "gib", "appIcon"]);
  for (const key of Object.keys(raw)) if (!known.has(key)) problems.push(`estilo desconocido ${key.slice(0, 40)}`);
  if (raw.loader !== undefined && !isId(LOADER_STYLES, raw.loader)) problems.push("cargadores no válidos");
  if (raw.rider !== undefined && !isId(RIDERS, raw.rider)) problems.push("adorno de las barras no válido");
  if (raw.splash !== undefined && !isId(SPLASH_SETS, raw.splash)) problems.push("frases de arranque no válidas");
  if (raw.gib !== undefined && !themeOutfitValid(raw.gib)) {
    problems.push("accesorios de Gib no válidos");
  }
  if (raw.appIcon !== undefined && typeof raw.appIcon !== "boolean") problems.push("icono de la app no válido");
  return problems;
}

/** The overrides in a stable order, empty ones left out (what is saved and exported). */
export function compactFlair(value: FlairOverrides): FlairOverrides {
  const clean = sanitizeFlair(value);
  const out: FlairOverrides = {};
  for (const key of ["loader", "rider", "splash", "gib", "appIcon"] as const) {
    if (clean[key] === undefined) continue;
    // A Gib field that sets no slot changes nothing.
    if (key === "gib" && !Object.keys(clean.gib ?? {}).length) continue;
    (out as Record<string, unknown>)[key] = clean[key];
  }
  return out;
}

/** The CSS mask (a data: URL of the drawing) for a rider; "none" for none. */
export function riderMask(id: RiderId): string {
  const rider = RIDERS.find((item) => item.id === id);
  if (!rider || !rider.box) return "none";
  const paths = (rider.d as readonly string[]).map((d) => `<path fill='black' fill-rule='evenodd' d='${d}'/>`).join("");
  const svg = `<svg xmlns='http://www.w3.org/2000/svg' viewBox='${rider.box}'>${paths}</svg>`;
  return `url("data:image/svg+xml,${encodeURIComponent(svg).replace(/'/g, "%27")}")`;
}

/** The splash captions and the closing line for a caption set. */
export function splashLines(id: SplashSetId): { lines: readonly string[]; done: string } {
  const set = SPLASH_SETS.find((item) => item.id === id) ?? SPLASH_SETS[0];
  return { lines: set.lines, done: set.done };
}

/** The colours of the regular Ember logo in public/favicon.svg: light, middle, dark and the glow behind. */
export const EMBER = { light: "#FFA15C", middle: "#F26B2A", dark: "#D9481C", glow: "#F27A3A" } as const;

/**
 * The app icon (public/favicon.svg) in other logo colours: the Ember stops replaced by `light`, `middle` and `dark`
 * (#rrggbb), the glow by the middle one. Anything that is not a plain hex colour keeps the template untouched.
 */
export function brandedIconSvg(template: string, colors: { light: string; middle: string; dark: string }): string {
  const hex = /^#[0-9a-f]{6}$/i;
  if (![colors.light, colors.middle, colors.dark].every((c) => hex.test(c))) return template;
  const swap: [string, string][] = [
    [EMBER.light, colors.light],
    [EMBER.middle, colors.middle],
    [EMBER.dark, colors.dark],
    [EMBER.glow, colors.middle],
  ];
  return swap.reduce((svg, [from, to]) => svg.replace(new RegExp(from, "gi"), to.toUpperCase()), template);
}
