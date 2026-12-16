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
import { GIB_ITEMS, GIB_SLOTS } from "../src/gib/accessories.ts";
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

// Gib's accessories: drawn, labelled, and Gib.tsx puts every slot's layer somewhere (src/gib/accessories.ts).
assert.ok(GIB_ITEMS.length >= 30, "at least 30 accessories");
for (const slot of GIB_SLOTS) assert.ok(GIB_ITEMS.filter((item) => item.slot === slot).length >= 4, `slot ${slot}: at least 4 accessories`);
for (const item of GIB_ITEMS) {
  assert.ok(item.label.trim() && /^<[a-z]/.test(item.art) && !item.art.includes("display="), `Gib accessory ${item.id}: drawing and label`);
  assert.ok(!/\bid=/.test(item.art), `Gib accessory ${item.id}: no ids (every Gib on the page would share them)`);
}
for (const marker of ["<!-- acc:head -->", "acc:neck", '<g class="g-all">', '<rect class="finger"']) assert.ok(gib.includes(marker), `Gib.tsx: no ${marker} anchor`);
for (const pose of ["poker", "laptop", "monday", "icon"]) {
  const svg = read(`../docs/brand/mascot/gib-${pose}.svg`);
  assert.ok(svg.includes("<!-- acc:head -->") && svg.includes("<!-- acc:neck") && svg.includes('<g class="g-all">'), `gib-${pose}.svg: accessory anchors`);
}
assert.ok(read("../docs/brand/mascot/gib-poker.svg").includes('<rect class="finger"'), "gib-poker.svg: the hand anchor");
assert.ok(css.includes(".gib.wears-bowtie .tie") && css.includes(".gib.wears-eyes .glasses"), "what an accessory replaces is hidden");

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
assert.deepEqual(resolveFlair(gentleman, {}).gib, { head: "tophat", face: "mustache", neck: "bowtie" });
assert.deepEqual(resolveFlair(gentleman, { gib: { head: "none", eyes: "monocle" } }).gib, { head: "none", face: "mustache", neck: "bowtie", eyes: "monocle" }, "a custom theme overrides Gib slot by slot");
assert.deepEqual(resolveFlair(gentleman, { gib: [] as never }).gib, { head: "none", eyes: "none", face: "none", neck: "none", hand: "none", back: "none" }, "an old empty list takes the base's accessories off");
assert.deepEqual(sanitizeFlair({ gib: ["cap", "wizard", "scarf"] }).gib, { head: "cap", eyes: "none", face: "none", neck: "scarf", hand: "none", back: "none" }, "an old list: one per slot, the rest emptied");
assert.deepEqual(sanitizeFlair({ gib: { head: "scarf", eyes: "glasses", hand: "nope", tail: "x" } }).gib, { eyes: "glasses" }, "items only in their own slot");
assert.deepEqual(compactFlair({ gib: {} }), {}, "a Gib field that sets nothing is left out");

// Hand-edited values: unknown ones are dropped from settings and refuse an import.
assert.deepEqual(sanitizeFlair({ loader: "disco", rider: "rocket", splash: 3, gib: { head: "cap", back: "cloak" }, appIcon: "yes", x: 1 }), { rider: "rocket", gib: { head: "cap" } });
assert.deepEqual(sanitizeFlair(null), {});
assert.deepEqual(sanitizeFlair([1, 2]), {});
assert.deepEqual(flairProblems(undefined), []);
assert.deepEqual(flairProblems({ loader: "retro", rider: "duck", splash: "geek", gib: ["wizard"], appIcon: true }), []);
assert.equal(flairProblems({ loader: "disco" }).length, 1);
assert.deepEqual(flairProblems({ gib: { head: "crown", hand: "none" } }), [], "per-slot Gib");
assert.deepEqual(flairProblems({ gib: ["mustache", "glasses"] }), [], "old theme files (a list) still import");
assert.equal(flairProblems({ gib: ["cloak"] }).length, 1);
assert.equal(flairProblems({ gib: { head: "glasses" } }).length, 1, "an item in another slot");
assert.equal(flairProblems({ gib: { tail: "cap" } }).length, 1, "an unknown slot");
assert.equal(flairProblems({ gib: "cap" }).length, 1);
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
