// Checks for src/flair.ts (theme flair: loaders, riders, captions, Gib, app icon) and that every registry entry has
// what it needs in the app (CSS rules, drawings): node --experimental-strip-types dev/flair-check.ts
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  DEFAULT_FLAIR,
  EMBER,
  LOADER_STYLES,
  RIDERS,
  SPLASH_SETS,
  brandedIconSvg,
  compactFlair,
  flairProblems,
  resolveFlair,
  riderMask,
  sanitizeFlair,
  splashLines,
} from "../src/flair.ts";
import { GIB_ACCESSORIES } from "../src/gib/prefs.ts";
import { BUILTIN_THEMES, builtinFlair } from "../src/themes.ts";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const css = read("../src/App.css");
const gib = read("../src/gib/Gib.tsx");

// Registries: unique ids, and the defaults name real entries.
for (const [name, list] of [["loaders", LOADER_STYLES], ["riders", RIDERS], ["captions", SPLASH_SETS]] as const) {
  const ids = list.map((item) => item.id);
  assert.equal(new Set(ids).size, ids.length, `${name}: repeated id`);
  assert.ok(list.every((item) => item.label.trim()), `${name}: every entry has a label`);
}
assert.deepEqual(sanitizeFlair(DEFAULT_FLAIR), DEFAULT_FLAIR, "the defaults are valid");

// Every loader style but the classic one has its rules; every rider draws something.
for (const loader of LOADER_STYLES.filter((item) => item.id !== "classic")) {
  assert.ok(css.includes(`:root[data-loader="${loader.id}"]`), `loader ${loader.id}: no rules in App.css`);
}
for (const rider of RIDERS) {
  if (rider.id === "none") {
    assert.equal(riderMask(rider.id), "none");
    continue;
  }
  assert.match(rider.box, /^-?\d+(\.\d+)? -?\d+(\.\d+)? \d+(\.\d+)? \d+(\.\d+)?$/, `rider ${rider.id}: viewBox`);
  assert.ok(rider.d.length > 0 && rider.d.every((d) => /^[MmLlHhVvCcSsQqTtAaZz0-9 .,-]+$/.test(d)), `rider ${rider.id}: plain path data`);
  const mask = riderMask(rider.id);
  assert.ok(mask.startsWith('url("data:image/svg+xml,') && mask.endsWith('")'), `rider ${rider.id}: a data URL`);
  assert.ok(!/["'()\s]/.test(mask.slice(5, -2)), `rider ${rider.id}: nothing that ends the url() early`);
}
for (const set of SPLASH_SETS) {
  assert.ok(set.lines.length > 0 && set.done.trim(), `captions ${set.id}: lines and a closing line`);
  assert.ok(set.lines.every((line) => line.length <= 48), `captions ${set.id}: lines fit under Gib`);
}
assert.deepEqual(splashLines("classic"), { lines: SPLASH_SETS[0].lines, done: "¡Listo!" });

// Every Gib accessory is drawn and has its display rule.
for (const name of GIB_ACCESSORIES) {
  assert.ok(gib.includes(`class="acc acc-${name}"`), `Gib accessory ${name}: no drawing in Gib.tsx`);
  assert.ok(css.includes(`:root[data-gib-acc~="${name}"] .gib:not(.acc-own) .acc-${name}`), `Gib accessory ${name}: no display rule`);
}

// Built-in themes: their flair is valid as written, and a custom theme's own choices win over its base's.
for (const theme of BUILTIN_THEMES) {
  const flair = builtinFlair(theme.id);
  assert.deepEqual(sanitizeFlair(flair), flair, `${theme.id}: flair has unknown values`);
  assert.ok(css.includes(`:root[data-theme="${theme.id}"]`) || theme.id === "dark", `${theme.id}: no tokens in App.css`);
}
const gentleman = builtinFlair("gentleman");
assert.equal(resolveFlair(gentleman, {}).rider, "mustache", "the base's flair");
assert.equal(resolveFlair(gentleman, { rider: "duck" }).rider, "duck", "the custom theme's flair wins");
assert.equal(resolveFlair(gentleman, { rider: "duck" }).loader, "elegant", "what it does not set comes from the base");
assert.deepEqual(resolveFlair(undefined, undefined), DEFAULT_FLAIR, "no flair at all");
assert.deepEqual(resolveFlair({}, { gib: [] }).gib, [], "an empty list takes Gib's accessories off");

// Hand-edited values: unknown ones are dropped from settings and refuse an import.
assert.deepEqual(sanitizeFlair({ loader: "disco", rider: "rocket", splash: 3, gib: ["cap", "cape"], appIcon: "yes", x: 1 }), { rider: "rocket", gib: ["cap"] });
assert.deepEqual(sanitizeFlair(null), {});
assert.deepEqual(sanitizeFlair([1, 2]), {});
assert.deepEqual(flairProblems(undefined), []);
assert.deepEqual(flairProblems({ loader: "retro", rider: "duck", splash: "geek", gib: ["wizard"], appIcon: true }), []);
assert.equal(flairProblems({ loader: "disco" }).length, 1);
assert.equal(flairProblems({ gib: ["cape"] }).length, 1);
assert.equal(flairProblems({ appIcon: 1 }).length, 1);
assert.equal(flairProblems({ hack: true }).length, 1);
assert.equal(flairProblems("retro").length, 1);
assert.deepEqual(Object.keys(compactFlair({ appIcon: false, rider: "duck", loader: "retro" })), ["loader", "rider", "appIcon"], "stable order");

// The app icon in other colours: every Ember colour of the real favicon is replaced, nothing else changes.
const favicon = read("../public/favicon.svg");
for (const color of Object.values(EMBER)) assert.ok(favicon.toUpperCase().includes(color), `favicon.svg has no ${color}`);
const pink = brandedIconSvg(favicon, { light: "#ff8cc6", middle: "#ff4da6", dark: "#d6247e" });
for (const color of Object.values(EMBER)) assert.ok(!pink.toUpperCase().includes(color), `${color} left in the branded icon`);
assert.ok(pink.includes("#FF8CC6") && pink.includes("#FF4DA6") && pink.includes("#D6247E"));
assert.equal(pink.length, favicon.length, "only colours change");
assert.equal(brandedIconSvg(favicon, { light: "red", middle: "#ff4da6", dark: "#d6247e" }), favicon, "a colour that is not #rrggbb keeps the icon");
assert.equal(brandedIconSvg(favicon, { light: '#fff"/><script>', middle: "#ff4da6", dark: "#d6247e" }), favicon);

console.log("flair-check: ok");
