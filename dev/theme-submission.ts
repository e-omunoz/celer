// The repo side of community theme submissions (docs/THEMES.md), run by .github/workflows/theme-submission.yml:
//   node --experimental-strip-types --no-warnings dev/theme-submission.ts validate
//   node --experimental-strip-types --no-warnings dev/theme-submission.ts accept
// It reads the issue from the event payload (GITHUB_EVENT_PATH) and talks to the API with GITHUB_TOKEN: issue text
// never goes through a shell. `validate` checks the theme in the issue and keeps one comment up to date with the
// result; `accept` (label theme-accepted, added by someone with write access) writes themes/community/<slug>/ with the
// theme and its images, adds a CHANGELOG line and opens the PR that closes the issue.
// The pure helpers are exported for dev/community-themes-check.ts.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { COMMUNITY_SLUG_RE, THEME_ASSET_RE } from "../src/themes.ts";
import { validateThemeText } from "./theme-validate.ts";

/** The headings GitHub writes for each field of .github/ISSUE_TEMPLATE/theme_submission.yml (its labels). */
export const FIELD_LABELS = {
  name: "Theme name · Nombre del tema",
  author: "Author · Autor",
  description: "Description · Descripción",
  theme_json: "Theme file · Fichero del tema (.celer-theme.json)",
  assets: "Images · Imágenes",
} as const;

export const COMMENT_MARKER = "<!-- celer-theme-submission -->";
export const ATTACHMENT_PREFIX = "https://github.com/user-attachments/";
export const MAX_ASSETS = 10;
export const MAX_ASSET_BYTES = 2 * 1024 * 1024;
const COMMUNITY_DIR = "themes/community";

/** The text under `### <label>` in an issue form body ("" when missing or left empty). */
export function issueSection(body: string, label: string): string {
  const lines = body.replace(/\r\n?/g, "\n").split("\n");
  const start = lines.findIndex((line) => line.trim() === `### ${label}`);
  if (start < 0) return "";
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((line) => /^### /.test(line));
  const text = (end < 0 ? rest : rest.slice(0, end)).join("\n").trim();
  return text === "_No response_" ? "" : text;
}

/** The JSON in a section: the first fenced block when there is one (render: json wraps it), else the whole text. */
export function extractJson(section: string): string {
  const fenced = /```[\w-]*\n([\s\S]*?)\n?```/.exec(section);
  return (fenced ? fenced[1] : section).trim();
}

/** Lowercase ASCII words joined by dashes, at most 30 characters (a community theme id is "community-<slug>"). */
export function slugify(text: string): string {
  return text
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 30)
    .replace(/-+$/g, "");
}

/** The folder for a theme named `name`: its slug, with "-2", "-3"… when another theme already has it. */
export function themeSlug(name: string, taken: string[]): string {
  const stem = slugify(name) || "tema";
  if (!taken.includes(stem)) return stem;
  for (let n = 2; ; n++) {
    const suffix = `-${n}`;
    const candidate = `${stem.slice(0, 30 - suffix.length).replace(/-+$/g, "")}${suffix}`;
    if (!taken.includes(candidate)) return candidate;
  }
}

export interface Attachment {
  url: string;
  /** The name the image had when it was dragged in (its alt text), "" when it had none. */
  alt: string;
}

/** Images uploaded to the issue (markdown images and links, <img src>), only from GitHub's attachment store. */
export function attachmentLinks(text: string): Attachment[] {
  const found: Attachment[] = [];
  const add = (url: string, alt: string) => {
    const clean = url.trim();
    if (!clean.startsWith(ATTACHMENT_PREFIX) || /[\s"'<>]/.test(clean)) return;
    if (!found.some((item) => item.url === clean)) found.push({ url: clean, alt: alt.trim() });
  };
  for (const m of text.matchAll(/!?\[([^\]]*)\]\((\S+?)\)/g)) add(m[2], m[1]);
  for (const m of text.matchAll(/<img\b[^>]*>/gi)) {
    const src = /\bsrc\s*=\s*"([^"]+)"/i.exec(m[0])?.[1] ?? "";
    const alt = /\balt\s*=\s*"([^"]*)"/i.exec(m[0])?.[1] ?? "";
    add(src, alt);
  }
  for (const m of text.matchAll(/https:\/\/github\.com\/user-attachments\/[^\s)"'<>\]]+/g)) add(m[0], "");
  return found;
}

export type ImageKind = "png" | "jpg" | "webp" | "svg";

/** What an image really is, from its bytes (never from its name or the server's content type). */
export function sniffImage(bytes: Uint8Array): ImageKind | null {
  const starts = (...sig: number[]) => sig.every((byte, i) => bytes[i] === byte);
  if (starts(0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a)) return "png";
  if (starts(0xff, 0xd8, 0xff)) return "jpg";
  if (starts(0x52, 0x49, 0x46, 0x46) && String.fromCharCode(...bytes.slice(8, 12)) === "WEBP") return "webp";
  const head = new TextDecoder("utf-8", { fatal: false }).decode(bytes.slice(0, 1024)).replace(/^﻿/, "").trimStart();
  if (/^(<\?xml[^>]*>\s*)?(<!--[\s\S]*?-->\s*)*<svg[\s>]/i.test(head)) return "svg";
  return null;
}

/**
 * An SVG with nothing that runs or loads: no scripts, foreignObject, DOCTYPE/entities, processing instructions,
 * event handlers, links outside the file (href, xlink:href, url() and @import that do not point at "#…").
 */
export function sanitizeSvg(svg: string): string {
  let out = svg
    .replace(/<!DOCTYPE[\s\S]*?(\[[\s\S]*?\])?\s*>/gi, "")
    .replace(/<!ENTITY[\s\S]*?>/gi, "")
    .replace(/<\?(?!xml\s)[\s\S]*?\?>/gi, "")
    .replace(/<script\b[\s\S]*?<\/script\s*>/gi, "")
    .replace(/<script\b[^>]*\/>/gi, "")
    .replace(/<foreignObject\b[\s\S]*?<\/foreignObject\s*>/gi, "")
    .replace(/<foreignObject\b[^>]*\/>/gi, "")
    .replace(/<(iframe|embed|object|audio|video|use)\b[^>]*\/>/gi, (tag) => (/^<use\b/i.test(tag) && /\bhref\s*=\s*["']#/i.test(tag) ? tag : ""))
    .replace(/<(iframe|embed|object|audio|video)\b[\s\S]*?<\/\1\s*>/gi, "")
    .replace(/\s+on[a-z]+\s*=\s*("[^"]*"|'[^']*'|[^\s>]+)/gi, "")
    .replace(/\s+(?:xlink:)?href\s*=\s*("(?!#)[^"]*"|'(?!#)[^']*'|(?!["'#])[^\s>]+)/gi, "")
    .replace(/@import[^;]*;?/gi, "")
    .replace(/url\(\s*(?!["']?#)[^)]*\)/gi, "none");
  // A second pass catches what the first one put together ("<scr<script></script>ipt>").
  if (/<script|<foreignObject|\son[a-z]+\s*=/i.test(out)) out = sanitizeSvg(out);
  return out;
}

/** A file name for an image: from the name it was dragged in with when usable, else "imagen-N"; never taken twice. */
export function assetFileName(alt: string, kind: ImageKind, used: Set<string>): string {
  const stem = slugify(alt.replace(/\.(png|jpe?g|webp|svg|gif)$/i, "")).slice(0, 40) || `imagen-${used.size + 1}`;
  let name = `${stem}.${kind}`;
  for (let n = 2; used.has(name) || !THEME_ASSET_RE.test(name); n++) name = `${stem.slice(0, 36)}-${n}.${kind}`;
  used.add(name);
  return name;
}

/** `raw` with every string that is one of the uploaded images (by URL or by its original name) replaced by its file. */
export function rewriteAssetRefs(raw: unknown, files: Map<string, string>): unknown {
  if (typeof raw === "string") return files.get(raw.trim()) ?? raw;
  if (Array.isArray(raw)) return raw.map((item) => rewriteAssetRefs(item, files));
  if (raw && typeof raw === "object") {
    return Object.fromEntries(Object.entries(raw as Record<string, unknown>).map(([key, value]) => [key, rewriteAssetRefs(value, files)]));
  }
  return raw;
}

/** CHANGELOG.md with `line` added under [Unreleased] › ### Added (both created when missing). */
export function changelogWithLine(text: string, line: string): string {
  const lines = text.replace(/\r\n?/g, "\n").split("\n");
  let at = lines.findIndex((item) => /^## \[Unreleased\]/.test(item));
  if (at < 0) {
    const first = lines.findIndex((item) => /^## /.test(item));
    at = first < 0 ? lines.length : first;
    lines.splice(at, 0, "## [Unreleased]", "");
  }
  const next = lines.findIndex((item, i) => i > at && /^## /.test(item));
  const end = next < 0 ? lines.length : next;
  const added = lines.findIndex((item, i) => i > at && i < end && /^### Added/.test(item));
  if (added >= 0) {
    let i = added + 1;
    while (i < end && lines[i].trim() !== "" && !/^### /.test(lines[i])) i++;
    lines.splice(i, 0, line);
  } else {
    let i = at + 1;
    while (i < end && lines[i].trim() === "") i++;
    lines.splice(i, 0, "### Added", line, "");
  }
  return lines.join("\n");
}

/** The author as credited in the README and the CHANGELOG: one line, plain characters, at most 60. */
export function authorCredit(text: string): string {
  return (text.split("\n")[0] ?? "").replace(/[^\p{L}\p{N} @._()-]/gu, "").replace(/\s+/g, " ").trim().slice(0, 60);
}

/** The validation comment: what passed or what to fix. */
export function validationComment(errors: string[], name?: string): string {
  if (!errors.length) {
    return `${COMMENT_MARKER}\n✅ **El tema «${name}» es válido.** Un mantenedor lo revisará; al aceptarlo (etiqueta \`theme-accepted\`) se abre el PR que lo incorpora.`;
  }
  return [
    COMMENT_MARKER,
    "❌ **El tema no se puede incorporar todavía.** Corrige esto editando la issue (se vuelve a comprobar sola):",
    "",
    ...errors.map((error) => `- ${error}`),
    "",
    "Pega en «Fichero del tema» el JSON que exporta Celer (*Ajustes › Editor de tema › Exportar*).",
  ].join("\n");
}

// ---------------------------------------------------------------- GitHub side

interface IssuePayload {
  number: number;
  title: string;
  body: string | null;
  labels?: { name: string }[];
}

const env = (name: string): string => {
  const value = process.env[name];
  if (!value) throw new Error(`Falta la variable ${name}`);
  return value;
};

async function gh<T = unknown>(method: string, path: string, body?: unknown): Promise<T> {
  const response = await fetch(`https://api.github.com${path}`, {
    method,
    headers: {
      authorization: `Bearer ${env("GITHUB_TOKEN")}`,
      accept: "application/vnd.github+json",
      "x-github-api-version": "2022-11-28",
      ...(body === undefined ? {} : { "content-type": "application/json" }),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  if (!response.ok) throw new Error(`${method} ${path}: ${response.status} ${await response.text()}`);
  return (response.status === 204 ? undefined : await response.json()) as T;
}

/** Writes the one bot comment of the issue: updates the earlier one instead of adding another. */
async function upsertComment(repo: string, issue: number, text: string): Promise<void> {
  const comments = await gh<{ id: number; body: string; user: { type: string } }[]>("GET", `/repos/${repo}/issues/${issue}/comments?per_page=100`);
  const mine = comments.find((comment) => comment.user.type === "Bot" && comment.body.includes(COMMENT_MARKER));
  if (mine) await gh("PATCH", `/repos/${repo}/issues/comments/${mine.id}`, { body: text });
  else await gh("POST", `/repos/${repo}/issues/${issue}/comments`, { body: text });
}

/** Downloads one attachment: GitHub's store only, redirects followed by hand (the token never leaves github.com). */
async function download(url: string): Promise<Uint8Array> {
  let current = url;
  for (let hop = 0; hop < 5; hop++) {
    const host = new URL(current).hostname;
    const response = await fetch(current, {
      redirect: "manual",
      headers: host === "github.com" ? { authorization: `Bearer ${env("GITHUB_TOKEN")}` } : {},
    });
    if (response.status >= 300 && response.status < 400) {
      const location = response.headers.get("location");
      if (!location) throw new Error("redirección sin destino");
      current = new URL(location, current).href;
      if (!current.startsWith("https://")) throw new Error("redirección no segura");
      continue;
    }
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const length = Number(response.headers.get("content-length") ?? 0);
    if (length > MAX_ASSET_BYTES) throw new Error("ocupa más de 2 MB");
    const bytes = new Uint8Array(await response.arrayBuffer());
    if (bytes.length > MAX_ASSET_BYTES) throw new Error("ocupa más de 2 MB");
    return bytes;
  }
  throw new Error("demasiadas redirecciones");
}

function readIssue(): IssuePayload {
  const event = JSON.parse(readFileSync(env("GITHUB_EVENT_PATH"), "utf8")) as { issue: IssuePayload };
  return event.issue;
}

/** The theme in the issue, checked: the parsed file, its name and every problem. */
function issueTheme(issue: IssuePayload) {
  const json = extractJson(issueSection(issue.body ?? "", FIELD_LABELS.theme_json));
  if (!json) return { errors: ["falta el fichero del tema (sección «Fichero del tema»)"] } as ReturnType<typeof validateThemeText>;
  return validateThemeText(json);
}

async function validate(): Promise<void> {
  const repo = env("GITHUB_REPOSITORY");
  const issue = readIssue();
  const { errors, name } = issueTheme(issue);
  await upsertComment(repo, issue.number, validationComment(errors, name));
  console.log(errors.length ? `Not valid:\n- ${errors.join("\n- ")}` : `Valid: ${name}`);
}

const git = (...args: string[]) => execFileSync("git", args, { stdio: "inherit" });

async function accept(): Promise<void> {
  const repo = env("GITHUB_REPOSITORY");
  const sender = env("SENDER_LOGIN");
  const issue = readIssue();
  const { permission } = await gh<{ permission: string }>("GET", `/repos/${repo}/collaborators/${encodeURIComponent(sender)}/permission`);
  if (permission !== "admin" && permission !== "write") {
    await gh("DELETE", `/repos/${repo}/issues/${issue.number}/labels/theme-accepted`).catch(() => undefined);
    await upsertComment(repo, issue.number, `${COMMENT_MARKER}\nSolo un mantenedor (permiso de escritura) puede aceptar un tema.`);
    console.log(`${sender} has ${permission} permission: not accepted`);
    return;
  }
  const check = issueTheme(issue);
  if (check.errors.length || !check.raw || !check.name) {
    await upsertComment(repo, issue.number, validationComment(check.errors, check.name));
    throw new Error(`The theme is not valid: ${check.errors.join("; ")}`);
  }
  const name = check.name;
  const taken = existsSync(COMMUNITY_DIR) ? readdirSync(COMMUNITY_DIR) : [];
  const slug = themeSlug(name, taken);
  if (!COMMUNITY_SLUG_RE.test(slug)) throw new Error(`bad slug ${slug}`);
  const dir = join(COMMUNITY_DIR, slug);
  mkdirSync(dir, { recursive: true });

  // Images: from the Imágenes section first, then anywhere in the issue (the JSON may point at one by its URL).
  const body = issue.body ?? "";
  const links = attachmentLinks(`${issueSection(body, FIELD_LABELS.assets)}\n${body}`);
  const skipped: string[] = [];
  const files = new Map<string, string>();
  const used = new Set<string>();
  for (const link of links) {
    if (used.size >= MAX_ASSETS) {
      skipped.push(`${link.url}: más de ${MAX_ASSETS} imágenes`);
      continue;
    }
    try {
      const bytes = await download(link.url);
      const kind = sniffImage(bytes);
      if (!kind) throw new Error("no es PNG, JPG, WebP ni SVG");
      const file = assetFileName(link.alt, kind, used);
      writeFileSync(join(dir, file), kind === "svg" ? sanitizeSvg(new TextDecoder().decode(bytes)) : bytes);
      files.set(link.url, file);
      if (link.alt) files.set(link.alt, file);
    } catch (error) {
      skipped.push(`${link.url}: ${error instanceof Error ? error.message : String(error)}`);
    }
  }

  const theme = rewriteAssetRefs(check.raw, files);
  writeFileSync(join(dir, "theme.celer-theme.json"), `${JSON.stringify(theme, null, 2)}\n`);
  const credit = authorCredit(issueSection(body, FIELD_LABELS.author));
  const description = issueSection(body, FIELD_LABELS.description);
  writeFileSync(
    join(dir, "README.md"),
    [`# ${name}`, "", description || "Community theme.", "", `- Author: ${credit || "unknown"}`, `- Submitted in #${issue.number}`, "- License: distributed with Celer under the same terms as the rest of the repository", ""].join("\n"),
  );
  writeFileSync("CHANGELOG.md", changelogWithLine(readFileSync("CHANGELOG.md", "utf8"), `- **Community theme «${name}»**${credit ? ` by ${credit}` : ""} (#${issue.number}).`));

  const branch = `theme/${slug}`;
  const title = `Themes: add ${name} (#${issue.number})`;
  git("config", "user.name", "github-actions[bot]");
  git("config", "user.email", "41898282+github-actions[bot]@users.noreply.github.com");
  git("checkout", "-B", branch);
  git("add", dir, "CHANGELOG.md");
  git("commit", "-m", title);
  git("push", "--force", "origin", `HEAD:refs/heads/${branch}`);

  const owner = repo.split("/")[0];
  const open = await gh<{ html_url: string }[]>("GET", `/repos/${repo}/pulls?state=open&head=${encodeURIComponent(`${owner}:${branch}`)}`);
  let url = open[0]?.html_url ?? "";
  const prBody = [
    `Closes #${issue.number}`,
    "",
    `Adds the community theme **${name}** in \`${dir}/\`${files.size ? ` with ${files.size} image(s)` : ""}. Opened by the theme-submission workflow; see docs/THEMES.md for what to review.`,
    ...(skipped.length ? ["", "Images left out:", ...skipped.map((item) => `- ${item}`)] : []),
  ].join("\n");
  if (!url) {
    try {
      url = (await gh<{ html_url: string }>("POST", `/repos/${repo}/pulls`, { title, head: branch, base: "main", body: prBody })).html_url;
    } catch (error) {
      console.error(error);
    }
  }
  const where = url ? `PR: ${url}` : `rama \`${branch}\` (no se pudo abrir el PR automáticamente: ábrelo desde ella)`;
  await upsertComment(
    repo,
    issue.number,
    [`${COMMENT_MARKER}`, `🎉 **Tema aceptado.** ${where}`, ...(skipped.length ? ["", "Imágenes que no se incorporaron:", ...skipped.map((item) => `- ${item}`)] : [])].join("\n"),
  );
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const mode = process.argv[2];
  const run = mode === "validate" ? validate : mode === "accept" ? accept : null;
  if (!run) {
    console.error("Uso: theme-submission.ts validate|accept");
    process.exit(2);
  }
  run().catch((error) => {
    console.error(error instanceof Error ? error.message : error);
    process.exit(1);
  });
}
