// Checks for src/flair.ts (theme flair: loaders, riders, captions, Gib, app icon) and that every registry entry has
// what it needs in the app (CSS rules, drawings): node --experimental-strip-types dev/flair-check.ts
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  APP_ICONS,
  DEFAULT_FLAIR,
  EMBER,
  FLAIR_CHOICES,
  LOADER_STYLES,
  SPLASH_BACKGROUNDS,
  RIDERS,
  SPLASH_SETS,
  brandedIconSvg,
  compactFlair,
  flairProblems,
  flairRoot,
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
for (const choice of FLAIR_CHOICES) {
  const ids = choice.options.map((item) => item.id);
  assert.equal(new Set(ids).size, ids.length, `${choice.key}: repeated id`);
  assert.ok(choice.options.every((item) => item.label.trim()), `${choice.key}: every entry has a label`);
  assert.ok(ids.includes(DEFAULT_FLAIR[choice.key]), `${choice.key}: the default is an option`);
  assert.ok(choice.label.trim() && choice.problem.trim(), `${choice.key}: label and import message`);
}
assert.deepEqual(
  [...FLAIR_CHOICES.map((choice) => choice.key), "gib"].sort(),
  Object.keys(DEFAULT_FLAIR).sort(),
  "every flair field is offered in the editor (Gib's has its own control)",
);
assert.deepEqual(sanitizeFlair(DEFAULT_FLAIR), DEFAULT_FLAIR, "the defaults are valid");
assert.ok(LOADER_STYLES.length >= 6 && RIDERS.length >= 10 && SPLASH_SETS.length >= 7, "the registries keep their content");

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
for (const background of SPLASH_BACKGROUNDS.filter((item) => item.id !== "auto")) {
  assert.ok(css.includes(`:root[data-splash-bg="${background.id}"] .splash-bg`), `splash background ${background.id}: no rules in App.css`);
}
const seen = new Set<string>();
for (const set of SPLASH_SETS) {
  if (set.id === "none") {
    assert.deepEqual([set.lines.length, set.done], [0, ""], "no captions at all");
    continue;
  }
  assert.ok(set.lines.length > 0 && set.done.trim(), `captions ${set.id}: lines and a closing line`);
  if (set.id !== "classic") assert.ok(set.lines.length >= 15, `captions ${set.id}: at least 15 lines`);
  assert.ok(set.lines.every((line) => line.length <= 48), `captions ${set.id}: lines fit under Gib`);
  for (const line of set.lines) {
    assert.ok(!seen.has(line), `captions ${set.id}: "${line}" repeated`);
    seen.add(line);
  }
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
assert.deepEqual(Object.keys(compactFlair({ appIcon: "mono", rider: "duck", loader: "retro" })), ["loader", "rider", "appIcon"], "stable order");

// 2.8 files said appIcon: true | false; they import unchanged and mean the logo colours or Celer's icon.
assert.deepEqual(sanitizeFlair({ appIcon: true }), { appIcon: "brand" });
assert.deepEqual(sanitizeFlair({ appIcon: false }), { appIcon: "celer" });
assert.deepEqual(flairProblems({ appIcon: false }), []);
assert.ok(APP_ICONS.every((icon) => flairProblems({ appIcon: icon.id }).length === 0));
assert.equal(flairProblems({ appIcon: "neon" }).length, 1);
// The new fields are checked like the old ones.
assert.deepEqual(flairProblems({ splashBg: "aurora", riderColor: "fx-2", riderSize: "large", riderSpeed: "fast", loaderSpeed: "slow" }), []);
assert.equal(flairProblems({ splashBg: "lava", riderSize: "xxl", loaderSpeed: 2 }).length, 3);
assert.deepEqual(sanitizeFlair({ splashBg: "lava", riderSize: "small" }), { riderSize: "small" });

// What goes on the document root.
const root = flairRoot(resolveFlair({ rider: "ghost", riderColor: "accent", riderSize: "large", riderSpeed: "fast", splashBg: "dots" }, { splash: "none" }));
assert.deepEqual(root.data, { loader: "classic", rider: "ghost", splashBg: "dots" });
assert.equal(root.vars["--fx-rider-color"], "var(--accent)");
assert.equal(root.vars["--fx-rider-scale"], "1.4");
assert.equal(root.vars["--fx-ride-speed"], "0.6");
assert.equal(root.vars["--fx-loader-speed"], "1");
assert.equal(root.vars["--fx-rider"], riderMask("ghost"));
for (const name of Object.keys(root.vars)) assert.ok(name === "--fx-rider" || css.includes(`var(${name}`), `${name} is used in App.css`);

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
