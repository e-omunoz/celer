// The app icon can follow the theme (its flair's appIcon, src/flair.ts): the "C" of public/favicon.svg drawn in the
// theme's logo colours (--brand-1..3), its accent or its text colour, in the browser tab and on the desktop window
// (title bar and taskbar). "celer" puts back the regular Ember icon. Called from applyTheme (state.ts) after the theme's
// tokens are on the root.

import { isTauri } from "../api";
import { luminance, parseColor, toHex } from "../contrast";
import { brandedIconSvg, type AppIconStyle } from "../flair";

const FAVICON = "/favicon.svg";
/** Pixels of the window icon drawn from the SVG (the system scales it down for the title bar and the taskbar). */
const WINDOW_ICON_SIZE = 256;

// What the window shows and what is wanted: "" for the bundled (Ember) icon, else the logo colours. Changes run one at
// a time and always end on the latest wish, so switching themes quickly never leaves the wrong icon behind.
let windowIcon = "";
let wanted = "";
let updating = false;
// The icon this window could not take: not tried again until the theme asks for another one.
let failed: string | null = null;
let template: Promise<string> | null = null;

/** The three stops of the "C" for each icon style, as CSS colours the browser resolves against the theme's tokens. */
const ICON_STOPS: Record<Exclude<AppIconStyle, "celer">, [string, string, string]> = {
  brand: ["var(--brand-1)", "var(--brand-2)", "var(--brand-3)"],
  accent: ["color-mix(in srgb, var(--accent) 62%, white)", "var(--accent)", "color-mix(in srgb, var(--accent) 72%, black)"],
  mono: ["color-mix(in srgb, var(--text) 70%, var(--bg))", "color-mix(in srgb, var(--text) 88%, var(--bg))", "var(--text)"],
};
/**
 * "Del color del texto" on a light theme: the tile is always dark, so a dark text colour would vanish on it. The C
 * takes the theme's light end instead (its background), in the same three shades.
 */
const MONO_ON_LIGHT: [string, string, string] = ["var(--bg)", "color-mix(in srgb, var(--bg) 88%, var(--text))", "color-mix(in srgb, var(--bg) 76%, var(--text))"];

export function applyAppIcon(style: AppIconStyle) {
  let colors = style === "celer" ? null : logoColors(ICON_STOPS[style]);
  if (style === "mono" && colors && (luminance(colors.dark) ?? 1) < 0.35) colors = logoColors(MONO_ON_LIGHT);
  const key = colors ? `${colors.light},${colors.middle},${colors.dark}` : "";
  void setFavicon(colors);
  if (!isTauri()) return;
  wanted = key;
  if (key === failed) return;
  failed = null;
  if (!updating) void syncWindowIcon();
}

/** The icon's colours as the browser computed them (any CSS colour, var() and color-mix() included), as #rrggbb. */
function logoColors(stops: [string, string, string]): { light: string; middle: string; dark: string } | null {
  const probe = document.createElement("span");
  probe.style.display = "none";
  document.body.appendChild(probe);
  try {
    const read = (color: string) => {
      probe.style.color = color;
      const rgba = parseColor(getComputedStyle(probe).color);
      return rgba ? toHex(rgba) : null;
    };
    const [light, middle, dark] = stops.map(read);
    return light && middle && dark ? { light, middle, dark } : null;
  } finally {
    probe.remove();
  }
}

function iconTemplate(): Promise<string> {
  template ??= fetch(FAVICON).then((response) => (response.ok ? response.text() : Promise.reject(new Error(String(response.status)))));
  return template;
}

async function brandedSvg(colors: { light: string; middle: string; dark: string }): Promise<string> {
  return brandedIconSvg(await iconTemplate(), colors);
}

let faviconKey = "";
async function setFavicon(colors: { light: string; middle: string; dark: string } | null) {
  const key = colors ? JSON.stringify(colors) : "";
  if (key === faviconKey) return;
  faviconKey = key;
  const link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
  if (!link) return;
  if (!colors) {
    link.setAttribute("href", FAVICON);
    return;
  }
  try {
    const href = `data:image/svg+xml,${encodeURIComponent(await brandedSvg(colors))}`;
    if (faviconKey === key) link.setAttribute("href", href);
  } catch {
    // No template (offline preview…): the regular icon stays.
  }
}

async function syncWindowIcon() {
  updating = true;
  try {
    while (wanted !== windowIcon) {
      const target = wanted;
      try {
        await setWindowIcon(target);
        windowIcon = target;
      } catch {
        // No icon change on this window (or no permission): keep the one it has, and do not retry on every
        // settings change.
        failed = target;
        return;
      }
    }
  } finally {
    updating = false;
  }
}

async function setWindowIcon(key: string) {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  if (!key) {
    const { defaultWindowIcon } = await import("@tauri-apps/api/app");
    const icon = await defaultWindowIcon();
    if (icon) await getCurrentWindow().setIcon(icon);
    return;
  }
  const [light, middle, dark] = key.split(",");
  const svg = await brandedSvg({ light, middle, dark });
  // Drawn here to RGBA, so the core needs no image-format feature.
  const picture = new Image(WINDOW_ICON_SIZE, WINDOW_ICON_SIZE);
  picture.src = `data:image/svg+xml,${encodeURIComponent(svg)}`;
  await picture.decode();
  const canvas = document.createElement("canvas");
  canvas.width = WINDOW_ICON_SIZE;
  canvas.height = WINDOW_ICON_SIZE;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("no 2d canvas");
  context.drawImage(picture, 0, 0, WINDOW_ICON_SIZE, WINDOW_ICON_SIZE);
  const { data } = context.getImageData(0, 0, WINDOW_ICON_SIZE, WINDOW_ICON_SIZE);
  const { Image: TauriImage } = await import("@tauri-apps/api/image");
  await getCurrentWindow().setIcon(await TauriImage.new(new Uint8Array(data.buffer), WINDOW_ICON_SIZE, WINDOW_ICON_SIZE));
}
