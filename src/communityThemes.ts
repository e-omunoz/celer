// Community themes (docs/THEMES.md): every themes/community/<slug>/theme.celer-theme.json and the images next to it
// are bundled by Vite at build time and registered with the theme list (src/themes.ts), so a theme merged into the
// repo reaches the next build with no other step. A file that does not pass the import checks is left out (the CI
// check dev/community-themes-check.ts keeps that from happening on main).

import { communityTheme, registerCommunityThemes, type CustomTheme } from "./themes";

const files = import.meta.glob<unknown>("../themes/community/*/theme.celer-theme.json", { eager: true, import: "default" });
const assets = import.meta.glob<string>("../themes/community/*/*.{png,jpg,jpeg,webp,svg}", { eager: true, import: "default", query: "?url" });

/** "../themes/community/<slug>/<file>" → [slug, file]. */
const parts = (path: string): [string, string] => {
  const [slug = "", file = ""] = path.split("/").slice(-2);
  return [slug, file];
};

const themes: CustomTheme[] = [];
for (const [path, raw] of Object.entries(files)) {
  const [slug] = parts(path);
  const urls: Record<string, string> = {};
  for (const [assetPath, url] of Object.entries(assets)) {
    const [assetSlug, file] = parts(assetPath);
    if (assetSlug === slug) urls[file] = url;
  }
  try {
    themes.push(communityTheme(slug, raw, urls));
  } catch (error) {
    console.warn(`Tema de la comunidad ${slug} descartado: ${error instanceof Error ? error.message : String(error)}`);
  }
}
themes.sort((a, b) => a.name.localeCompare(b.name, "es"));
registerCommunityThemes(themes);
