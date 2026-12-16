// The Gentleman Sexy theme also wears its own app icon: the pink "C" in the browser tab and on the desktop window
// (title bar and taskbar). Any other theme puts back the regular Ember icon. Called from applyTheme (state.ts).

import { isTauri } from "../api";

const FAVICON = "/favicon.svg";
const GENTLEMAN_FAVICON = "/brand/gentleman-favicon.svg";
const GENTLEMAN_ICON = "/brand/gentleman-icon.png";

// The window starts with the bundled (Ember) icon. Changes run one at a time and always end on the latest wish,
// so switching themes quickly never leaves the wrong icon behind.
let windowIconGentleman = false;
let wantedGentleman = false;
let updating = false;
// The icon this window could not take: not tried again until the theme asks for the other one.
let failedGentleman: boolean | null = null;

export function applyAppIcon(gentleman: boolean) {
  const link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
  const href = gentleman ? GENTLEMAN_FAVICON : FAVICON;
  if (link && link.getAttribute("href") !== href) link.setAttribute("href", href);
  if (!isTauri()) return;
  wantedGentleman = gentleman;
  if (gentleman === failedGentleman) return;
  failedGentleman = null;
  if (!updating) void syncWindowIcon();
}

async function syncWindowIcon() {
  updating = true;
  try {
    while (wantedGentleman !== windowIconGentleman) {
      const target = wantedGentleman;
      try {
        await setWindowIcon(target);
        windowIconGentleman = target;
      } catch {
        // No icon change on this window (or no permission): keep the one it has, and do not retry on every
        // settings change.
        failedGentleman = target;
        return;
      }
    }
  } finally {
    updating = false;
  }
}

async function setWindowIcon(gentleman: boolean) {
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  if (!gentleman) {
    const { defaultWindowIcon } = await import("@tauri-apps/api/app");
    const icon = await defaultWindowIcon();
    if (icon) await getCurrentWindow().setIcon(icon);
    return;
  }
  // Decoded here to RGBA, so the core needs no image-format feature.
  const { Image } = await import("@tauri-apps/api/image");
  const bitmap = await createImageBitmap(await (await fetch(GENTLEMAN_ICON)).blob());
  const canvas = document.createElement("canvas");
  canvas.width = bitmap.width;
  canvas.height = bitmap.height;
  const context = canvas.getContext("2d");
  if (!context) throw new Error("no 2d canvas");
  context.drawImage(bitmap, 0, 0);
  const { data } = context.getImageData(0, 0, bitmap.width, bitmap.height);
  await getCurrentWindow().setIcon(await Image.new(new Uint8Array(data.buffer), bitmap.width, bitmap.height));
}
