// Validates Celer theme files (.celer-theme.json) with the app's own import checks (src/themes.ts), so a theme that
// passes here imports in the app and loads as a community theme (docs/THEMES.md).
//   node --experimental-strip-types --no-warnings dev/theme-validate.ts <file> [<file>…]
// Prints every problem per file; exits 1 when any file has one. The theme-submission workflow uses validateThemeText.
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";
import { themeFileFatal, themeFileProblems } from "../src/themes.ts";

export interface ThemeCheck {
  /** Every reason the theme is refused (empty: valid). */
  errors: string[];
  /** The parsed file, when it is JSON. */
  raw?: Record<string, unknown>;
  /** The theme's name, when it has a usable one. */
  name?: string;
}

/** The checks a community theme must pass: the importer's, plus a real name (it becomes the folder and PR name). */
export function validateThemeText(text: string): ThemeCheck {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch (error) {
    return { errors: [`El fichero no es JSON válido (${error instanceof Error ? error.message : String(error)})`] };
  }
  const fatal = themeFileFatal(raw);
  if (fatal) return { errors: [fatal] };
  const file = raw as Record<string, unknown>;
  const errors = themeFileProblems(file);
  const name = typeof file.name === "string" ? file.name.trim() : "";
  if (!name) errors.push("falta el nombre del tema");
  return { errors, raw: file, name: name || undefined };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const paths = process.argv.slice(2);
  if (!paths.length) {
    console.error("Uso: node --experimental-strip-types dev/theme-validate.ts <tema.celer-theme.json> [...]");
    process.exit(2);
  }
  let failed = false;
  for (const path of paths) {
    let text: string;
    try {
      text = readFileSync(path, "utf8");
    } catch (error) {
      console.error(`${path}: no se puede leer (${error instanceof Error ? error.message : String(error)})`);
      failed = true;
      continue;
    }
    const { errors, name } = validateThemeText(text);
    if (errors.length) {
      failed = true;
      console.error(`${path}: ${errors.length} problema(s)`);
      for (const error of errors) console.error(`  - ${error}`);
    } else console.log(`${path}: válido («${name}»)`);
  }
  process.exit(failed ? 1 : 0);
}
