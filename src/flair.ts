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
  { id: "minimal", label: "Minimalistas (una línea fina)" },
  { id: "orbit", label: "Órbitas" },
  { id: "terminal", label: "Terminal (máquina de escribir)" },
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
    // A thin ribbon whose curls cross themselves: filled by the non-zero rule and outlined (as Gib wears it), or it
    // breaks into pieces at bar size.
    rule: "nonzero",
    stroke: 2.4,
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
  {
    id: "plane",
    label: "Avión de papel",
    box: "0 0 32 17",
    d: ["M0 7L31 0L11 10z", "M11 10L31 0L19 17L15.5 12z"],
  },
  {
    id: "ghost",
    label: "Fantasma",
    box: "0 0 14 14",
    d: ["M0 7a7 7 0 0 1 14 0v7l-2.33-2l-2.33 2l-2.34-2l-2.33 2l-2.34-2L0 14z M3.5 5h2.5v3H3.5z M8.5 5H11v3H8.5z"],
  },
  {
    id: "snail",
    label: "Caracol (para las consultas lentas)",
    box: "0 0 30 18",
    d: [
      // Shell (a ring round a dot), sitting on the foot; head raised on the right with two feelers.
      "M4 9.5a7.5 7.5 0 1 0 15 0a7.5 7.5 0 1 0-15 0z M7.5 9.5a4 4 0 1 0 8 0a4 4 0 1 0-8 0z",
      "M10 9.5a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0z",
      "M0 17.5C0 16 1.5 15.5 3 15.5H20.5C21.8 15.5 22.5 14.5 22.5 13V9.8C22.5 8.2 23.6 7 25.2 7C27 7 28 8.3 28 10V12.5C28 15.5 25.8 17.5 22 17.5z",
      "M23.6 7.3L21.8 2.3L23 1.9L24.8 6.9z M25.6 7.1L27.6 2L28.8 2.4L26.8 7.5z",
      "M21.1 2a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0-2.6 0z M26.9 2a1.3 1.3 0 1 0 2.6 0a1.3 1.3 0 1 0-2.6 0z",
    ],
  },
  {
    id: "cat",
    label: "Gato",
    box: "0 0 20 17",
    d: ["M2 0l5 4.2h6L18 0v9.5c0 4.2-3.6 7.5-8 7.5S2 13.7 2 9.5z M5.8 8h2.2v2.2H5.8z M12 8h2.2v2.2H12z"],
  },
  {
    id: "bolt",
    label: "Rayo",
    box: "0 0 18 20",
    d: ["M11 0L1.5 11.5h6.2L5.5 20L16.5 7.8h-6.3L13 0z"],
  },
  {
    id: "coffee",
    label: "Taza de café",
    box: "0 0 23 19",
    d: [
      "M1 6h15v6a7 7 0 0 1-7 7H8a7 7 0 0 1-7-7z",
      "M16 7.2h2.2a3.4 3.4 0 0 1 0 6.8H16v-2.2h2.2a1.2 1.2 0 0 0 0-2.4H16z",
      "M5 0.5h1.6v4H5z M9 0h1.6v4.5H9z",
    ],
  },
] as const;
export type RiderId = (typeof RIDERS)[number]["id"];

/**
 * Start-up captions: one at random, then in turn while the workspace loads, then `done`. "classic" keeps Celer's own
 * sober ones; "none" shows no caption at all (the brand alone).
 */
export const SPLASH_SETS = [
  {
    id: "classic",
    label: "Las de Celer",
    lines: [
      "Preparando tu espacio de trabajo…",
      "Ordenando las pestañas…",
      "Recuperando tus consultas…",
      "Afinando el editor…",
      "Repasando las conexiones guardadas…",
      "Calentando motores…",
    ],
    done: "¡Listo!",
  },
  { id: "none", label: "Sin frases", lines: [], done: "" },
  {
    id: "gentleman",
    label: "De caballero",
    lines: [
      "Atusándome el bigote…",
      "Planchando la corbata…",
      "Abrochándome los gemelos…",
      "Sacando brillo a los zapatos…",
      "Sirviendo el SQL con clase…",
      "Peinándome con gomina…",
      "Ajustándome el nudo Windsor…",
      "Doblando el pañuelo del bolsillo…",
      "Dando cuerda al reloj de bolsillo…",
      "Eligiendo los tirantes a juego…",
      "Pidiendo los datos por favor…",
      "Agitando el martini, no removiendo…",
      "Cediendo el paso a las transacciones…",
      "Quitándome el sombrero ante el índice…",
      "Perfumando las tablas…",
      "Encerando el bastón…",
    ],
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
      "Probando a apagar y encender…",
      "Escapando de Vim…",
      "Contando de 0 a 9 en binario…",
      "Resolviendo conflictos de merge…",
      "Pidiendo más café a la máquina…",
      "Cerrando paréntesis huérfanos…",
      "Convirtiendo cafeína en código…",
      "Esquivando un NullPointerException…",
      "Consultando Stack Overflow…",
    ],
    done: "¡Compilado a la primera!",
  },
  {
    id: "retro",
    label: "Recreativa",
    lines: [
      "INSERT COIN…",
      "Cargando nivel 1…",
      "Soplando el cartucho…",
      "Esperando al jugador 2…",
      "Rebobinando la cinta con un boli…",
      "Arriba, arriba, abajo, abajo…",
      "Buscando la princesa en otro castillo…",
      "Recogiendo monedas extra…",
      "Guardando partida en la tarjeta…",
      "Ajustando el tracking del vídeo…",
      "Esquivando fantasmas en el laberinto…",
      "Subiendo al marcador de récords…",
      "Calentando el tubo de la tele…",
      "Pulsando START con decisión…",
      "Cambiando las pilas del mando…",
      "Desbloqueando el nivel secreto…",
    ],
    done: "READY PLAYER ONE",
  },
  {
    id: "dba",
    label: "De DBA",
    lines: [
      "Pasando el VACUUM por los pasillos…",
      "Actualizando estadísticas…",
      "Revisando quién bloquea a quién…",
      "Negociando con el optimizador…",
      "Dando de comer al pool de conexiones…",
      "Quitando un SELECT * de producción…",
      "Leyendo el plan de ejecución…",
      "Comprobando la última copia…",
      "Rotando los logs de transacciones…",
      "Recordando la contraseña de sa…",
      "Pidiendo permiso para un ALTER TABLE…",
      "Descartando el DROP sin WHERE…",
      "Defragmentando índices a mano…",
      "Haciendo COMMIT con fe…",
      "Esperando a que acabe el batch nocturno…",
      "Normalizando hasta la tercera forma…",
    ],
    done: "Todo en verde.",
  },
  {
    id: "kitchen",
    label: "De cocina",
    lines: [
      "Picando los datos en juliana…",
      "Precalentando el horno a 180°…",
      "Dejando reposar los índices…",
      "Batiendo las claves primarias…",
      "Salpimentando la consulta…",
      "Pelando las columnas una a una…",
      "Montando las tablas a punto de nieve…",
      "Reduciendo la salsa de resultados…",
      "Emplatando el conjunto de filas…",
      "Probando de sal el JOIN…",
      "Sacando el GROUP BY del congelador…",
      "Marinando las vistas toda la noche…",
      "Friendo el caché a fuego lento…",
      "Rallando un poco de metadatos…",
      "Desglasando el historial…",
      "Poniendo la mesa del editor…",
    ],
    done: "¡Oído, cocina!",
  },
  {
    id: "space",
    label: "Espaciales",
    lines: [
      "Control de misión, aquí Celer…",
      "Comprobando los propulsores…",
      "Alineando los satélites de datos…",
      "Calculando la órbita de la consulta…",
      "Presurizando la cabina…",
      "Buscando vida en el esquema…",
      "Corrigiendo el rumbo tres grados…",
      "Cargando combustible criogénico…",
      "Esquivando una lluvia de meteoritos…",
      "Saludando a la Estación Espacial…",
      "Desplegando los paneles solares…",
      "Sincronizando con Houston…",
      "Abrochando los cinturones…",
      "Entrando en hipervelocidad…",
      "Midiendo la gravedad del bug…",
      "Iniciando cuenta atrás: 3, 2, 1…",
    ],
    done: "¡Despegue!",
  },
] as const;
export type SplashSetId = (typeof SPLASH_SETS)[number]["id"];

/** Speeds for the loaders and the rider: a factor on their durations (on top of the theme's animation speed). */
export const FLAIR_SPEEDS = [
  { id: "slow", label: "Lenta", factor: 1.6 },
  { id: "normal", label: "Normal", factor: 1 },
  { id: "fast", label: "Rápida", factor: 0.6 },
] as const;
export type FlairSpeed = (typeof FLAIR_SPEEDS)[number]["id"];

/** The colour the rider is painted in: one of the theme's tokens. */
export const RIDER_COLORS = [
  { id: "fx-1", label: "Efecto 1", css: "var(--fx-1)" },
  { id: "fx-2", label: "Efecto 2", css: "var(--fx-2)" },
  { id: "fx-3", label: "Efecto 3", css: "var(--fx-3)" },
  { id: "accent", label: "El de acento", css: "var(--accent)" },
  { id: "text", label: "El del texto", css: "var(--text)" },
] as const;
export type RiderColor = (typeof RIDER_COLORS)[number]["id"];

export const RIDER_SIZES = [
  { id: "small", label: "Pequeño", factor: 0.75 },
  { id: "medium", label: "Mediano", factor: 1 },
  { id: "large", label: "Grande", factor: 1.4 },
] as const;
export type RiderSize = (typeof RIDER_SIZES)[number]["id"];

/** The start-up splash's background: CSS rules under `:root[data-splash-bg="<id>"]`. "auto" is the loader style's. */
export const SPLASH_BACKGROUNDS = [
  { id: "auto", label: "La de los cargadores" },
  { id: "solid", label: "Color liso" },
  { id: "glow", label: "Halo suave" },
  { id: "gradient", label: "Degradado" },
  { id: "aurora", label: "Aurora (en movimiento)" },
  { id: "dots", label: "Puntos" },
  { id: "grid", label: "Cuadrícula" },
] as const;
export type SplashBackground = (typeof SPLASH_BACKGROUNDS)[number]["id"];

/**
 * The window and browser-tab icon: Celer's Ember "C", or the "C" in the theme's logo colours (--brand-1..3), its
 * accent or its text colour (brand/appIcon.ts). Older theme files say `appIcon: true | false` (logo colours or not).
 */
export const APP_ICONS = [
  { id: "celer", label: "El de Celer" },
  { id: "brand", label: "Con los colores del logo" },
  { id: "accent", label: "Con el color de acento" },
  { id: "mono", label: "Del color del texto" },
] as const;
export type AppIconStyle = (typeof APP_ICONS)[number]["id"];

export interface ThemeFlair {
  loader: LoaderStyle;
  loaderSpeed: FlairSpeed;
  splashBg: SplashBackground;
  splash: SplashSetId;
  rider: RiderId;
  riderColor: RiderColor;
  riderSize: RiderSize;
  riderSpeed: FlairSpeed;
  appIcon: AppIconStyle;
  /**
   * What the theme puts on Gib, per body slot (src/gib/accessories.ts). The user's own choice for a slot wins unless it
   * is «Del tema» (Ajustes › Apariencia › Gib); a custom theme overrides its base slot by slot.
   */
  gib: GibThemeOutfit;
}

/** What a custom theme changes against its base: only the fields it sets. */
export type FlairOverrides = Partial<ThemeFlair>;

export const DEFAULT_FLAIR: ThemeFlair = {
  loader: "classic",
  loaderSpeed: "normal",
  splashBg: "auto",
  splash: "classic",
  rider: "none",
  riderColor: "fx-1",
  riderSize: "medium",
  riderSpeed: "normal",
  appIcon: "celer",
  gib: {},
};

type ChoiceKey = Exclude<keyof ThemeFlair, "gib">;

/**
 * Every single-choice field of the flair, in the order the theme editor (Estilo) shows them: a new option list is one
 * entry here and the editor, the import checks and the saved files pick it up.
 */
export const FLAIR_CHOICES: readonly { key: ChoiceKey; label: string; hint?: string; options: readonly { id: string; label: string }[]; problem: string }[] = [
  { key: "loader", label: "Cargadores", hint: "Indicadores de carga, barras de progreso y la pantalla de inicio. Sus colores, en «Logo y efectos».", options: LOADER_STYLES, problem: "cargadores no válidos" },
  { key: "loaderSpeed", label: "Velocidad de los cargadores", options: FLAIR_SPEEDS, problem: "velocidad de los cargadores no válida" },
  { key: "splashBg", label: "Fondo de la pantalla de inicio", options: SPLASH_BACKGROUNDS, problem: "fondo de la pantalla de inicio no válido" },
  { key: "splash", label: "Frases de la pantalla de inicio", options: SPLASH_SETS, problem: "frases de arranque no válidas" },
  { key: "rider", label: "Adorno de las barras de progreso", options: RIDERS, problem: "adorno de las barras no válido" },
  { key: "riderColor", label: "Color del adorno", options: RIDER_COLORS, problem: "color del adorno no válido" },
  { key: "riderSize", label: "Tamaño del adorno", options: RIDER_SIZES, problem: "tamaño del adorno no válido" },
  { key: "riderSpeed", label: "Velocidad del adorno", options: FLAIR_SPEEDS, problem: "velocidad del adorno no válida" },
  { key: "appIcon", label: "Icono de la aplicación", hint: "En la barra de título, la barra de tareas y la pestaña del navegador.", options: APP_ICONS, problem: "icono de la app no válido" },
];

/** The saved order of the fields (settings and exported files). */
const FLAIR_KEYS = ["loader", "loaderSpeed", "splashBg", "splash", "rider", "riderColor", "riderSize", "riderSpeed", "gib", "appIcon"] as const;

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
  const out: Record<string, unknown> = {};
  for (const choice of FLAIR_CHOICES) if (isId(choice.options, raw[choice.key])) out[choice.key] = raw[choice.key];
  // Up to v2.8 a list of accessories; now one per slot (sanitizeThemeOutfit reads both).
  const gib = sanitizeThemeOutfit(raw.gib);
  if (gib) out.gib = gib;
  // Theme files and settings from 2.8: the icon was only "logo colours or not".
  if (typeof raw.appIcon === "boolean") out.appIcon = raw.appIcon ? "brand" : "celer";
  return out as FlairOverrides;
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
  const known = new Set<string>(FLAIR_KEYS);
  for (const key of Object.keys(raw)) if (!known.has(key)) problems.push(`estilo desconocido ${key.slice(0, 40)}`);
  for (const choice of FLAIR_CHOICES) {
    const given = raw[choice.key];
    if (given === undefined || isId(choice.options, given)) continue;
    if (choice.key === "appIcon" && typeof given === "boolean") continue;
    problems.push(choice.problem);
  }
  if (raw.gib !== undefined && !themeOutfitValid(raw.gib)) {
    problems.push("accesorios de Gib no válidos");
  }
  return problems;
}

/** The overrides in a stable order, empty ones left out (what is saved and exported). */
export function compactFlair(value: FlairOverrides): FlairOverrides {
  const clean = sanitizeFlair(value);
  const out: FlairOverrides = {};
  for (const key of FLAIR_KEYS) {
    if (clean[key] === undefined) continue;
    // A Gib field that sets no slot changes nothing.
    if (key === "gib" && !Object.keys(clean.gib ?? {}).length) continue;
    (out as Record<string, unknown>)[key] = clean[key];
  }
  return out;
}

/** What applyTheme (state.ts) puts on the document root for a flair: data attributes and CSS custom properties. */
export function flairRoot(flair: ThemeFlair): { data: Record<string, string>; vars: Record<string, string> } {
  const factor = (list: readonly { id: string; factor: number }[], id: string) => list.find((item) => item.id === id)?.factor ?? 1;
  return {
    data: { loader: flair.loader, rider: flair.rider, splashBg: flair.splashBg },
    vars: {
      "--fx-rider": riderMask(flair.rider),
      ...riderShape(flair.rider),
      "--fx-rider-color": RIDER_COLORS.find((item) => item.id === flair.riderColor)?.css ?? "var(--fx-1)",
      "--fx-rider-scale": String(factor(RIDER_SIZES, flair.riderSize)),
      "--fx-ride-speed": String(factor(FLAIR_SPEEDS, flair.riderSpeed)),
      "--fx-loader-speed": String(factor(FLAIR_SPEEDS, flair.loaderSpeed)),
    },
  };
}

/**
 * The rider's box: its drawing's aspect ratio (width over height) and a height factor that gives a square drawing about
 * the area of a wide one. A fixed 3:1 box drew a cat or a ghost at a third of the size of the rocket or the mustache.
 */
export function riderShape(id: RiderId): { "--fx-rider-aspect": string; "--fx-rider-h": string } {
  const rider = RIDERS.find((item) => item.id === id);
  const [, , w, h] = (rider?.box ?? "").split(/\s+/).map(Number);
  const aspect = w > 0 && h > 0 ? w / h : 3;
  const height = Math.min(1.6, Math.max(1, Math.sqrt(3 / aspect)));
  return { "--fx-rider-aspect": aspect.toFixed(3), "--fx-rider-h": height.toFixed(3) };
}

/** The CSS mask (a data: URL of the drawing) for a rider; "none" for none. */
export function riderMask(id: RiderId): string {
  const rider = RIDERS.find((item) => item.id === id);
  if (!rider || !rider.box) return "none";
  const rule = "rule" in rider ? rider.rule : "evenodd";
  const stroke = "stroke" in rider ? ` stroke='black' stroke-width='${rider.stroke}' stroke-linejoin='round'` : "";
  const paths = (rider.d as readonly string[]).map((d) => `<path fill='black' fill-rule='${rule}'${stroke} d='${d}'/>`).join("");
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
