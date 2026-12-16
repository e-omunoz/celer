// Checks for the community themes (docs/THEMES.md): every themes/community/<slug>/theme.celer-theme.json passes the
// app's import checks and loads as a community theme, the images it names are in its folder, and the pure helpers of
// the submission workflow (dev/theme-submission.ts) and the issue form stay in step.
//   node --experimental-strip-types --no-warnings dev/community-themes-check.ts
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import {
  BUILTIN_THEMES,
  COMMUNITY_SLUG_RE,
  CUSTOM_PREFIX,
  communityTheme,
  communityThemes,
  registerCommunityThemes,
  resolveTheme,
  resolveThemeAssets,
  themeAssetRefs,
  importThemeJson,
} from "../src/themes.ts";
import { sanitizeSettings } from "../src/settingsSections.ts";
import { validateThemeText } from "./theme-validate.ts";
import {
  ATTACHMENT_PREFIX,
  FIELD_LABELS,
  assetFileName,
  attachmentLinks,
  authorCredit,
  changelogWithLine,
  extractJson,
  issueSection,
  rewriteAssetRefs,
  sanitizeSvg,
  sniffImage,
  themeSlug,
  validationComment,
} from "./theme-submission.ts";

// ---------------------------------------------------------------- the themes in the repo

const DIR = "themes/community";
const slugs = readdirSync(DIR).filter((entry) => statSync(join(DIR, entry)).isDirectory());
assert.ok(slugs.length > 0, "at least the sample community theme is there");
const names = new Set<string>(BUILTIN_THEMES.map((theme) => theme.label.toLowerCase()));
const loaded = [];
for (const slug of slugs) {
  assert.match(slug, COMMUNITY_SLUG_RE, `${slug}: folder name is a slug`);
  const file = join(DIR, slug, "theme.celer-theme.json");
  assert.ok(existsSync(file), `${slug}: has theme.celer-theme.json`);
  const text = readFileSync(file, "utf8");
  const check = validateThemeText(text);
  assert.deepEqual(check.errors, [], `${slug}: valid theme`);
  assert.ok(!names.has(check.name!.toLowerCase()), `${slug}: name «${check.name}» is not taken by another theme`);
  names.add(check.name!.toLowerCase());
  const files = readdirSync(join(DIR, slug));
  for (const ref of themeAssetRefs(check.raw)) assert.ok(files.includes(ref), `${slug}: image ${ref} is in the folder`);
  for (const asset of files.filter((f) => /\.(png|jpe?g|webp|svg)$/i.test(f))) {
    const bytes = readFileSync(join(DIR, slug, asset));
    assert.ok(bytes.length <= 2 * 1024 * 1024, `${slug}/${asset}: at most 2 MB`);
    assert.ok(sniffImage(bytes), `${slug}/${asset}: really an image`);
    if (asset.endsWith(".svg")) assert.equal(sanitizeSvg(bytes.toString("utf8")), bytes.toString("utf8"), `${slug}/${asset}: SVG already clean`);
  }
  // Loads as the app loads it, and imports as a user's file would.
  const theme = communityTheme(slug, JSON.parse(text), {});
  assert.equal(theme.id, `community-${slug}`);
  assert.equal(importThemeJson(text, "x", []).name, check.name);
  loaded.push(theme);
}

// ---------------------------------------------------------------- registry and theme choice

registerCommunityThemes(loaded);
registerCommunityThemes(loaded);
assert.equal(communityThemes().length, loaded.length, "registering twice adds nothing");
const sample = loaded.find((theme) => theme.id === "community-aurora")!;
assert.ok(sample, "the sample theme loads");
const resolved = resolveTheme(`${CUSTOM_PREFIX}community-aurora`, { systemDark: true, lightChoice: "light", darkChoice: "dark", themes: [] });
assert.equal(resolved.custom?.id, "community-aurora", "a community theme resolves without being in settings");
assert.equal(resolved.base, sample.base);
assert.equal(sanitizeSettings({ theme: "custom:community-aurora", customThemes: [] }).patch.theme, "custom:community-aurora", "settings keep a community choice");
assert.equal(sanitizeSettings({ theme: "custom:community-nope", customThemes: [] }).patch.theme, undefined, "an unknown one is dropped");

// ---------------------------------------------------------------- assets

const urls = { "fondo.png": "/assets/fondo-abc.png" };
assert.deepEqual(resolveThemeAssets({ a: "fondo.png", b: ["./fondo.png", "otro.png"], c: 3, d: "#fff" }, urls), {
  a: "/assets/fondo-abc.png",
  b: ["/assets/fondo-abc.png", "otro.png"],
  c: 3,
  d: "#fff",
});
assert.deepEqual([...themeAssetRefs({ a: "fondo.png", b: { c: "./x.svg" }, d: "../etc/passwd.png", e: "#123" })], ["fondo.png", "x.svg"]);
assert.throws(() => communityTheme("Bad Slug", JSON.parse(readFileSync(join(DIR, "aurora/theme.celer-theme.json"), "utf8"))));
assert.throws(() => communityTheme("ok", { kind: "celer-theme", base: "dark", colors: { "--bg": "url(x)" } }), /no es un color/);

// ---------------------------------------------------------------- validator

assert.match(validateThemeText("{").errors[0], /JSON válido/);
assert.deepEqual(validateThemeText('{"kind":"other"}').errors, ["El fichero no es un tema de Celer"]);
assert.deepEqual(validateThemeText('{"kind":"celer-theme","base":"dark"}').errors, ["falta el nombre del tema"]);
assert.ok(validateThemeText('{"kind":"celer-theme","name":"X","base":"dark","colors":{"--bg":"red","--nope":"red"},"radius":99}').errors.length === 2);

// ---------------------------------------------------------------- issue form

const template = readFileSync(".github/ISSUE_TEMPLATE/theme_submission.yml", "utf8");
for (const [id, label] of Object.entries(FIELD_LABELS)) {
  assert.ok(template.includes(`id: ${id}\n`), `form has field ${id}`);
  assert.ok(template.includes(`label: ${label}\n`), `form labels ${id} as the workflow reads it`);
}
assert.match(template, /labels: \[theme-submission\]/);
const body = [
  `### ${FIELD_LABELS.name}`,
  "",
  "Aurora",
  "",
  `### ${FIELD_LABELS.author}`,
  "",
  "_No response_",
  "",
  `### ${FIELD_LABELS.theme_json}`,
  "",
  "```json",
  '{"kind":"celer-theme","name":"Aurora","base":"dark"}',
  "```",
  "",
  `### ${FIELD_LABELS.assets}`,
  "",
  `![fondo.png](${ATTACHMENT_PREFIX}assets/1234-abcd)`,
  `<img width="300" alt="Captura" src="${ATTACHMENT_PREFIX}assets/5678">`,
  "![evil](https://evil.example/x.png) [also](https://github.com/other/x.png)",
].join("\r\n");
assert.equal(issueSection(body, FIELD_LABELS.name), "Aurora");
assert.equal(issueSection(body, FIELD_LABELS.author), "", "_No response_ is empty");
assert.equal(issueSection(body, FIELD_LABELS.description), "", "missing section is empty");
assert.deepEqual(JSON.parse(extractJson(issueSection(body, FIELD_LABELS.theme_json))).name, "Aurora");
assert.equal(extractJson(' {"a":1} '), '{"a":1}', "unfenced JSON is taken as is");
assert.deepEqual(attachmentLinks(body), [
  { url: `${ATTACHMENT_PREFIX}assets/1234-abcd`, alt: "fondo.png" },
  { url: `${ATTACHMENT_PREFIX}assets/5678`, alt: "Captura" },
]);

// ---------------------------------------------------------------- slugs, names, credits

assert.equal(themeSlug("Café Noir!", []), "cafe-noir");
assert.equal(themeSlug("Café Noir", ["cafe-noir"]), "cafe-noir-2");
assert.equal(themeSlug("¡¡!!", []), "tema");
assert.ok(themeSlug("A very very long theme name that goes on and on", []).length <= 30);
for (const name of ["Café Noir", "x".repeat(80), "Ñandú — 2"]) assert.match(themeSlug(name, []), COMMUNITY_SLUG_RE);
const used = new Set<string>();
assert.equal(assetFileName("fondo.png", "png", used), "fondo.png");
assert.equal(assetFileName("fondo.png", "png", used), "fondo-2.png");
assert.equal(assetFileName("", "svg", used), "imagen-3.svg");
assert.equal(authorCredit("@ana `rm -rf` <b>\nsecond"), "@ana rm -rf b");
assert.deepEqual(rewriteAssetRefs({ x: `${ATTACHMENT_PREFIX}assets/1`, y: ["fondo.png"], z: 1 }, new Map([[`${ATTACHMENT_PREFIX}assets/1`, "a.png"], ["fondo.png", "fondo.png"]])), {
  x: "a.png",
  y: ["fondo.png"],
  z: 1,
});

// ---------------------------------------------------------------- images

assert.equal(sniffImage(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0])), "png");
assert.equal(sniffImage(new Uint8Array([0xff, 0xd8, 0xff, 0xe0])), "jpg");
assert.equal(sniffImage(new TextEncoder().encode("RIFF\0\0\0\0WEBPVP8 ")), "webp");
assert.equal(sniffImage(new TextEncoder().encode('<?xml version="1.0"?>\n<svg xmlns="http://www.w3.org/2000/svg"/>')), "svg");
assert.equal(sniffImage(new TextEncoder().encode("<html><svg/></html>")), null);
assert.equal(sniffImage(new TextEncoder().encode("GIF89a")), null);
const dirty = [
  '<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" onload="alert(1)">',
  "<script>alert(1)</script><scr<script></script>ipt>alert(2)</script>",
  '<foreignObject><div onclick="x()"/></foreignObject>',
  '<image href="https://evil.example/a.png"/><image xlink:href="data:image/png;base64,AAAA"/>',
  '<use href="#shape"/><a href="javascript:alert(1)"><rect fill="url(#grad)" style="background:url(https://evil.example/t)"/></a>',
  "<style>@import url(https://evil.example/s.css); rect { fill: red }</style>",
  '<circle ONMOUSEOVER = \'x()\' r="2"/></svg>',
].join("");
const clean = sanitizeSvg(dirty);
for (const bad of [/<script/i, /onload|onclick|onmouseover/i, /foreignObject/i, /evil\.example/, /javascript:/, /data:image/, /@import/]) {
  assert.doesNotMatch(clean, bad, `SVG cleaned of ${bad}`);
}
assert.match(clean, /<use href="#shape"\/>/, "internal references stay");
assert.match(clean, /fill="url\(#grad\)"/, "internal url(#…) stays");
assert.match(clean, /<circle r="2"\/>/);

// ---------------------------------------------------------------- CHANGELOG and comments

const log = "# Changelog\n\n## [Unreleased]\n\n### Added\n- **One** thing\n  wrapped.\n\n### Fixed\n- x\n\n## [1.0.0]\n";
assert.equal(changelogWithLine(log, "- new"), "# Changelog\n\n## [Unreleased]\n\n### Added\n- **One** thing\n  wrapped.\n- new\n\n### Fixed\n- x\n\n## [1.0.0]\n");
assert.equal(changelogWithLine("# C\n\n## [Unreleased]\n\n## [1.0.0]\n", "- new"), "# C\n\n## [Unreleased]\n\n### Added\n- new\n\n## [1.0.0]\n");
assert.ok(changelogWithLine(readFileSync("CHANGELOG.md", "utf8"), "- probe").includes("- probe"));
assert.match(validationComment([], "Aurora"), /celer-theme-submission[\s\S]*válido/);
assert.match(validationComment(["a", "b"]), /- a\n- b/);

// ---------------------------------------------------------------- workflow hygiene

const workflow = readFileSync(".github/workflows/theme-submission.yml", "utf8");
assert.match(workflow, /^permissions: \{\}$/m, "least privilege by default");
assert.doesNotMatch(workflow, /\$\{\{\s*github\.event\.(issue|comment)\.(body|title)/, "issue text is never interpolated");

console.log(`community-themes-check: ${slugs.length} community theme(s) OK`);
