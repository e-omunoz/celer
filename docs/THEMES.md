# Community themes

Anyone can propose a theme made in Celer's theme editor. An accepted theme ships with the next build: it appears in
*Ajustes › Apariencia* next to the built-in themes, marked **Comunidad**, in the command palette (*Tema: …*) and in
the light/dark choices of *Seguir al sistema*. Community themes are read-only in the app (with one in use, the theme editor opens a copy as the user's own); their
source files are in
[`themes/community/`](../themes/community/), ready to import with the theme editor and adapt.

## Proposing a theme

1. Make the theme in *Ajustes › Editor de tema* and check the *Contraste* tab: pairs below AA are the first thing a
   reviewer asks about.
2. Open the [theme submission form](https://github.com/e-omunoz/celer/issues/new?template=theme_submission.yml)
   (Celer's *Proponer este tema* opens it already filled) and paste the file *Exportar* wrote into
   *Fichero del tema*, unchanged.
3. Drag into *Imágenes* the images the theme uses and a screenshot of it. An image the theme names by file
   (`"fondo.png"`) must be uploaded with that same name; an image can also be referenced by its upload URL.
4. Tick the licence box: the theme and its images are published in this repository and distributed with Celer on the
   same terms as the rest of it.

A bot checks the theme when the issue is opened and every time it is edited, and keeps **one** comment with the
result. Fix what it lists by editing the issue.

## What is checked automatically

`dev/theme-validate.ts` runs the same checks as the app's importer (`src/themes.ts`, `themeFileFatal` and
`themeFileProblems`), so a theme that passes imports in the app:

- it is a Celer theme file (`"kind": "celer-theme"`), from this version or an older one, with a valid built-in base;
- it has a name (60 characters at most, no control characters);
- every colour names a known token and is a plain CSS colour (no `url()`, `expression()`, …);
- fonts are plain family names; radius, row height and animation speed are within the editor's ranges;
- the flair (loader, rider, captions, Gib accessories) uses known values.

To check a file locally: `node --experimental-strip-types --no-warnings dev/theme-validate.ts my.celer-theme.json`.

## What reviewers check

- **Contrast**: text, muted text, buttons and syntax colours readable on their backgrounds (the editor's *Contraste*
  tab lists the pairs; AA is the bar).
- **Coherence**: the whole interface, not only the editor: explorer, grid (selection, changed cells), dialogs, Gib.
- **Name**: not taken by another theme, not offensive, not a trademark.
- **Images**: the uploader's own work, reasonable size, nothing sensitive. SVGs are cleaned on acceptance, but look at
  them anyway.

## Acceptance

A maintainer (write or admin permission) adds the label **`theme-accepted`**. The workflow
(`.github/workflows/theme-submission.yml`, logic in `dev/theme-submission.ts`) then:

1. checks again that the person who added the label may accept, and that the theme is valid;
2. picks a slug from the theme name (`Café Noir` → `cafe-noir`, `-2`… when taken) and creates branch `theme/<slug>`;
3. writes `themes/community/<slug>/theme.celer-theme.json` and a `README.md` with the description and credits;
4. downloads the images linked in the issue, **only** from `https://github.com/user-attachments/`: PNG, JPG, WebP or
   SVG by their content (not their name), at most 2 MB each and 10 per theme. SVGs lose scripts, event handlers,
   `foreignObject` and every reference outside the file. References to an image in the theme (its upload URL or the
   name it was uploaded with) are rewritten to the file name in the folder;
5. adds a line to `CHANGELOG.md` under *[Unreleased]* and opens the PR **"Themes: add &lt;name&gt; (#n)"** with
   "Closes #n".

Merging the PR closes the issue, and the next build includes the theme: `src/communityThemes.ts` bundles every
`themes/community/*/theme.celer-theme.json` and the images next to it (`import.meta.glob`), so there is no other step.
`dev/community-themes-check.ts`, run by CI with the other logic checks, refuses a folder whose theme is not valid,
whose name is taken or whose images are missing.

Notes for maintainers:

- *Settings › Actions › General › Allow GitHub Actions to create and approve pull requests* must be on for the PR to
  be opened; without it the branch is pushed and the issue comment says to open the PR from it.
- A PR opened with the workflow token does not start other workflows: close and reopen it (or push to it) to run CI.
- Adding `theme-accepted` again re-creates the branch from the current issue text.

## Theme assets in the app

A string in a community theme that names one of the theme's own images (`"fondo.png"` or `"./fondo.png"`) resolves to
the URL the build gave that image (`resolveThemeAssets` in `src/themes.ts`). Fields that take an image use that; the
checks only allow images (`png`, `jpg`, `jpeg`, `webp`, `svg`) from the theme's own folder.
