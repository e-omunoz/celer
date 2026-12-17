# Changelog

All notable changes to Celer are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/lang/es/).

## [Unreleased]

## [2.10.0] - 2026-12-17

### Added
- **MongoDB, the first non-relational engine (core).** A native driver (official `mongodb` crate) that connects by
  `mongodb://` / `mongodb+srv://` string or host, port, user and options, with TLS and SSH tunnels; runs mongosh-style
  statements (`find` with `sort`/`skip`/`limit`, `aggregate`, `countDocuments`, `distinct`, inserts, updates, deletes,
  indexes, `runCommand`, `use`, `show`) without ever running JavaScript; shows documents as a grid (nested values as
  JSON), pages through large collections, cancels on the server, and lists databases, collections, views, sampled
  fields and indexes. Read-only connections and the MCP server only let reads through.
- **MongoDB in the interface.** The connection form takes a `mongodb://` / `mongodb+srv://` URI or host, port, user
  and options (TLS off by default, the URI's password moved to the credential store), with MongoDB's logo in the
  explorer and engine lists; DBeaver and DbVisualizer MongoDB connections migrate. The explorer shows databases,
  collections and views, sampled fields with their types, and indexes, with a menu of its own (open, console with
  `find()`, templates, count, export, import, drop with confirmation) and without SQL generation, ER diagram, schema
  compare or test data. The console highlights mongosh-style statements and completes `db.`, collections, methods,
  operators and fields, with live templates; the AI assistant writes MongoDB statements; the transaction switch is
  hidden. The «Registro» panel shows the selected document as JSON and «Copiar como JSON» keeps nested values. A
  collection opens like a table with a JSON filter and sort, editing of top-level values and new, cloned or deleted
  documents saved by `_id`; export and import (JSON/CSV/Excel into a collection) work. A JSON export of a collection
  or query writes whole documents in Extended JSON (nested objects and arrays, `$oid`, `$date`, `$numberDecimal`), so
  the file can be imported back; there is no SQL INSERT export for MongoDB. Numbers of mixed types read as the widest
  one (int and long make a long column), so an edited NumberLong stays a long. The collection viewer says
  «colección», shows Datos / Campos / Índices / Script with a field count that does not follow the filter, and the
  document panel wraps nested JSON under its own indentation.

## [2.9.1] - 2026-12-17

### Fixed
- **Tamaño de la interfaz scales the whole app.** Every text size is relative to it now, including tab titles, toolbars,
  the status bar, dialog labels, the theme editor and the results grid (its text, header and row height), so 11 or
  18 px no longer shows two text sizes side by side.
- **Theme editor.** The Contraste list shows every pair with failing ones first, in readable colours even when the
  text colour is the broken one; small windows get one scroller instead of nested ones; labels wrap instead of being
  cut; colour-mix tokens show an rgb() value; a new theme's Acento tab is no longer marked as changed; the per-slot Gib
  selects show their whole names; the Funciones colour now reaches function calls in the SQL editor and the preview.
- **Layout at small windows.** The busy overlay shrinks with a narrow results pane; the ER diagram toolbar wraps; the
  table viewer keeps the table name and fits its toolbar in two rows, with the ORDER BY placeholder whole; the import
  dialog's drop zone fills the dialog; the test data Ejemplo column stays inside; the database picker keeps «main» whole
  next to a long connection name; the AI model select is no longer cut; tabs keep a readable width and the bar scrolls.
- **Menus and toasts.** A button's menu (+ Nuevo, Ayuda…) opens under its button; toasts move to the top while a dialog
  is open instead of covering its buttons; Gib no longer covers the pending-changes buttons or a dialog opened during
  his start-up hop.
- **Start-up and loaders.** The window no longer flashes the default dark theme before a light one; the Minimalistas
  spinner and splash line, and Gib's thought bubble, show on light and glowing backgrounds; square riders (Gato, Pato,
  Fantasma…) are drawn as large as wide ones.
- **Gib.** The balloon floats upright whenever he raises his arm; the guitar shows its body; the chef hat shows on light
  tiles; the hand tiles frame the item; the Clásico swatch shows the theme's tie colour.
- **Accessibility.** The focus ring passes 3:1 on light themes; the explorer tree and the results grid show keyboard
  focus, and Tab leaves the grid after its last cell; a selected row's detail and Fjord's field hints pass 4.5:1; the
  «Del color del texto» app icon shows on light themes.
- **Gib's bubble no longer covers your work.** While a tip is open the window gives up a strip above the status bar for
  it, so the grid, the results toolbar and the busy card move up instead of hiding under it; a tip he opened himself
  steps aside while «Cargar todo» or a reload runs, and the bubble grows with Tamaño de la interfaz instead of wrapping
  into a narrow column.
- **SQL editor colours.** Table and schema names take the Tablas y esquemas colour; the active line shows inside the
  current-statement band; the completion list follows the editor text size. In the theme editor's preview the
  parameter colour, the active line, Gib's fur and tie and Tamaño de la interfaz now show too.
- **Theme editor at large sizes and small windows.** Its own labels stay readable while the draft's secondary text is
  not; token names, the theme picker, the footer note and the search placeholder are no longer cut mid-word; the
  search and group tabs stay in view while the tokens scroll; the contrast samples and level chips fit their rows.
- **More of the interface follows Tamaño de la interfaz.** The explorer's rows (and density), the busy card, context
  menus and Gib's accessory tiles (whose labels now hyphenate instead of breaking at any letter).
- **Small windows.** The side panels give way so the console keeps its connection name (with an ellipsis, never just
  the icon), its database and the result actions; the footers of Reportar un fallo and Nueva conexión stay in view;
  the table viewer's connection name ends in an ellipsis; the Gib preview in Ajustes stays in view while you scroll.
- **Visual polish.** The start-up no longer paints the previous theme for a second after a theme change; the progress
  bar's segment rides with its rider; the Órbitas ring, the top hat and the headphones show on light or dark
  backgrounds; Gib puts the balloon away while thinking instead of holding it over his face; export format cards read
  as cards on dark themes; toasts raised before a dialog wait instead of covering its title, and explanations in toasts
  and the bug report use the interface font; the search palette's highlighted detail passes 4.5:1; the WHERE field
  uses the room of a wide toolbar.
- **Gib stays out of the data.** His bubble, the greeting included, moves up only the columns it stands over (the
  workspace, and the right panel when it reaches it), so no empty band runs across the explorer and the stripe; short
  words take two lines instead of a narrow column; the grid keeps room under its last row for his head.
- **Readable everywhere.** The Terminal and Elegantes splash captions pass 4.5:1 on light themes, Alto contraste claro
  included; the highlighted completion's detail passes 4.5:1 on every theme; in the theme editor the selected tab, the
  nav, the heading, the picker and Guardar stay legible while the draft's main text is not.
- **Small windows, round three.** Dialogs scroll with their footer pinned (Exportar at 900x600 and size 18); dialogs
  opened over the ER diagram show on top of it; the theme editor scrolls as a whole with its search, tabs and footer in
  view and brings the selected tab into the strip; result tabs end in an ellipsis and keep their row count; with a side
  panel open the start page cards, the Historial and Biblioteca searches, the Variables value and the table viewer's
  tabs (on a line of their own) fit instead of being cut.

## [2.9.0] - 2026-12-17

### Added
- **Community themes.** Themes proposed by users now ship with Celer, marked *Comunidad* in *Ajustes › Apariencia*,
  the command palette and the *Seguir al sistema* choices. A new *Proponer un tema* issue form takes the exported
  `.celer-theme.json` and its images; a workflow validates it with the app's own import checks and keeps one comment
  with the result, and when a maintainer adds `theme-accepted` it writes `themes/community/<slug>/` (images downloaded
  only from GitHub's attachment store, SVGs cleaned), adds the CHANGELOG line and opens the PR that closes the issue.
  Once merged, the next build includes the theme. First one: *Aurora*, with its own loaders, aurora start-up sky,
  paper-plane rider and a winter outfit for Gib. How it works: docs/THEMES.md.
- **Theme editor: almost every part of the SQL editor and the results grid is themable.** Every syntax token
  (keywords, operators, functions, types, strings, numbers, booleans/NULL, comments, identifiers, quoted identifiers,
  tables, parameters, punctuation, brackets, syntax errors) takes a colour plus bold, italic and underline; the editor's
  text, gutter, line numbers, active line and its gutter, cursor colour and width, selection with and without focus,
  other occurrences, matched and unmatched brackets, search results, the current-statement band, the warning
  underline, fold marks, scrollbar, the completion list and tooltips; font size, line height, letter spacing and
  ligatures. The grid adds its background, text, header text, NULL, dates and true/false. Untouched, every built-in
  and existing theme looks exactly as before.
- **A better theme editor.** Search across every token, groups split into *Sintaxis SQL*, *Editor*, *Autocompletado y
  avisos* and *Tabla de resultados*, undo/redo (buttons and Ctrl+Z / Ctrl+Y), reset per token and per group, *Copiar
  de otro tema…* (the group shown, or the whole theme, from any built-in or own theme), contrast warnings right under
  each colour that falls below WCAG AA, author and description fields, and a live preview with the real SQL editor on
  a sample that shows every token, a grid with every kind of cell, the completion list and a dialog. It no longer
  overflows in small windows: under ~820 px it stacks in one column.
- **Proponer al proyecto.** A theme can be proposed for inclusion in Celer from the editor: it is checked (a name of its
  own, something changed, valid values), saved and offered for export, its JSON is copied to the clipboard and GitHub's
  *Proponer un tema* form opens with the name, author and description filled in; the JSON goes in *Tema (JSON)* and
  any image in *Imágenes*.
- **More theme flair.** Three new loader styles (*Minimalistas* with a hairline sweep, *Órbitas* with dots circling
  the spinners and Gib on the start-up screen, *Terminal* with a `|/-\` spinner, block cursor and captions typed out),
  six new riders (paper plane, ghost, snail, cat, lightning bolt, coffee cup) and three new caption sets (*De DBA*,
  *De cocina*, *Espaciales*) plus a *Sin frases* option; the existing sets grow to 15+ lines each.
- **More of the theme's style is editable** (Ajustes › Editor de tema › Estilo): the start-up screen's background
  (solid, soft glow, gradient, moving aurora, dots, grid), the loaders' speed, the rider's colour, size and speed, and
  the app icon in the accent or text colour besides the logo colours. Theme files from 2.8 import unchanged; the new
  fields are checked on import. Fósforo now uses the Terminal loaders and Synthwave a grid behind its start-up screen.
### Changed
- **Gib's accessories by body slot, 37 of them.** Ajustes › Apariencia › Gib groups them in *Cabeza* (gorra, gorro de
  lana, chistera, sombrero vaquero, gorro de mago, corona, gorro de fiesta, gorro de cocinero, antenas, cascos),
  *Ojos* (gafas, gafas de sol, monóculo, antifaz, gafas pixeladas, parche pirata), *Cara* (bigote, bigote de manillar,
  barba, nariz de payaso, pipa), *Cuello* (bufanda, pajarita, collar de perlas, medalla, pañuelo, acreditación),
  *Mano* (taza, varita, llave inglesa, lupa, rosa, globo) and *Espalda* (capa, mochila cohete, alas, guitarra). One per
  slot, combinable, each tile a live preview of the whole outfit, with *Ninguno* per slot, *Quitar todo* and *Todo del
  tema*. Every accessory follows his head, arm and body through every pose, mood and idle activity; the bow tie
  replaces the tie and anything over his eyes replaces the laptop pose's glasses.
- **A theme dresses Gib slot by slot, and your choice wins.** The theme's accessories used to be added on top of
  yours, so you could not take off the Gentleman mustache; now each slot shows the theme's item only while it is on
  *Del tema*, and the settings preview shows exactly what every Gib wears. The theme editor picks the theme's item per
  slot (or *Nada*, or the base theme's). Gentleman Sexy now brings top hat, mustache and bow tie; Synthwave sunglasses
  and a jetpack; Fósforo headphones and a badge.
- Theme files use format version 2 only when they carry the new parts (text styles, editor metrics, the new tokens,
  the new loaders, riders and splash choices, Gib's outfit by slot, the app icon choice); others are still written as
  version 1 so older Celer versions keep reading them (they decline a version-2 file as made by a newer Celer
  instead of calling it invalid).

### Fixed
- Gib's accessories missing in places: glasses and monocle vanished whenever he worked at the laptop (busy overlays,
  the E-R diagram, the empty editor), and the settings preview did not show what the theme put on him. Your previous
  accessories and theme files from 2.7–2.8 (a list of accessories) are read into the new slots.
- A rider no longer pushes the results grid down when a query starts, rides without making the page lay out on every
  frame, and stands still at the start of the bar with reduced animations instead of vanishing.
- Start-up captions stay on screen long enough to be read and no longer wrap under Gib with a large interface font.
- The *Elegantes* start-up screen's light sweep has soft edges instead of hard wedges, and the second and third
  effect colours are dark enough to read on the light themes.
- The *Elegantes* start-up screen no longer shows the edges of its turning sheen in the corners of the window.
- The *Bigote* rider no longer breaks into pieces on the progress bars, and the *Caracol* rider is redrawn so it reads as a
  snail at bar size.
- The *Comunidad* badge in the theme picker no longer covers the theme's sample SQL.
- A new theme nobody has touched can no longer be proposed to the project: the accent it takes from its base theme does
  not count as a change.

### Dependencies
- December update of the npm (17) and Rust (24) dependencies from Dependabot, plus security fixes for cookie,
  curve25519-dalek, p521, rustls-webpki, url and semver (`npm audit` and `cargo audit` report no vulnerabilities).
  SolidJS stays on 1.9 because 2.0 is not yet supported by lucide-solid; SSH tunnels keep every cipher, key exchange
  and encrypted-key format they had (russh 0.66 moved them behind features).

## [2.8.0] - 2026-12-16

### Added
- **Theme flair: loaders, riders, captions, Gib and app icon as theme options.** Ajustes › Editor de tema has a new
  *Estilo* tab: loader style (*Clásicos*, *Elegantes* with glow and heartbeat, *Retro de 8 bits* with steps and a
  blinking cursor), something riding the progress bars and leading the start-up caption (*Bigote*, *Cohete*, *Patito
  de goma*, *Marciano pixelado*), the start-up captions (*De caballero*, *Frikis*, *Recreativa*), what the theme puts
  on Gib and whether the app icon (title bar, taskbar, browser tab) takes the logo colours. A new *Logo y efectos*
  colour group sets the logo's three tones and the three effect colours. Every choice can stay "from the base theme",
  travels in the exported theme file and is checked on import.
- **Three themes with flair**: **Gentleman Sexy** (pinks and gold, elegant loaders, a mustache riding the bars and on
  Gib, gentlemanly captions, pink accent while the accent is still the default one), **Synthwave** (neon magenta and
  cyan, 8-bit loaders, a rocket, arcade captions, glasses on Gib) and **Fósforo** (green-phosphor terminal, 8-bit
  loaders, a pixel alien, geek captions, headphones on Gib). Each takes its own app icon in its logo colours; any
  other theme keeps the regular Ember icon and loaders.
- **New Gib accessories**: mustache, monocle, wizard hat and antennae (Ajustes › Apariencia › Gib).

## [2.7.0] - 2026-12-16

### Added
- **Azure CLI sign-in starts the session when there is none**: the *Microsoft Entra ID · Azure CLI* method runs `az login`
  (system browser) if Azure CLI has no account or its session expired, and asks for the token again. Other failures,
  such as a resource the tenant does not have, are shown as they are. The MCP server never opens it.

### Fixed
- **Entra ID sign-in to Azure Database for PostgreSQL and MySQL**: the token was requested for
  `https://ossrdbms-aad.windows.net`, a resource that does not exist, so every Entra method failed with
  `AADSTS500011` ("resource principal ... was not found in the tenant"). It now asks for
  `https://ossrdbms-aad.database.windows.net`, the one `az account get-access-token --resource-type oss-rdbms` uses.
- **Updating Celer no longer hangs while an assistant's MCP server is running** (#253): the updater waited for every
  `celer.exe` of the install folder to exit, including the window-less `celer.exe --mcp` an AI assistant keeps open,
  so it sat at "Esperando a que Celer se cierre". It now ignores those processes and closes them before replacing the
  files (the assistant starts a new one on its next call).

## [2.6.0] - 2026-12-15

### Added
- **Microsoft Entra ID sign-in** for SQL Server / Azure SQL / Synapse / Fabric, Azure Database for PostgreSQL and
  Azure Database for MySQL. The connection form has a new *Inicio de sesión* selector: **navegador** (opens the system
  browser on Connect, authorization code + PKCE; a browser already signed in to the work account goes through without
  typing, and MFA works), **usuario y contraseña** (not for accounts that need MFA), **service principal**, **Azure CLI**
  (`az login` of the machine) and a **pasted token**. After the first sign-in the refresh token lives in the system's
  credential store, so the next connections, and a session that outlives its token (about an hour), renew it without
  opening anything. The MCP server only signs in silently. Tenant and application id are optional (by default any
  work or school account and the public client of Azure CLI); a JDBC URL with `authentication=ActiveDirectory…` fills
  the form. SQL Server uses the TDS federated login; PostgreSQL and MySQL take the token as the password (MySQL with the
  cleartext plugin over TLS), and without a user they take the account's name from the token.

## [2.5.0] - 2026-11-26

### Added
- **Multiple selection in the results grid** (#218): Ctrl+click (Cmd+click on macOS) on a row number or any cell
  adds that row to the selection or takes it out, keeping the rest, so rows 2, 5 and 9 (or 5 and 5000, with pages
  loaded in between) can be selected together and are highlighted. Shift+click selects the rows from the last one
  clicked, Ctrl+Shift+click adds that range; a plain click, an arrow key or Esc go back to the single selection, and
  sorting, filtering or running again clear it. Copies (Ctrl+C, Ctrl+Shift+C, every *Copiar como* format), Supr in a
  table tab (pending until saved, then deleted by key) and the new *Exportar selección…* take exactly the selected
  rows, in screen order; the status bar shows how many rows are selected and its statistics cover only them. Ctrl+click
  on a foreign-key value still opens the referenced row.
- **Exportar selección…** in the grid's menu writes the selected rows and columns (every export format, Excel
  included) from what the grid holds, without running the query again.

### Changed
- **Completion offers the query's columns first** (#219): with tables named in `FROM`/`JOIN`/`UPDATE`/`INTO`, the list
  in `WHERE`, `AND`/`OR`, `ON`, `GROUP BY`, `ORDER BY`, `HAVING`, `SET`, the `SELECT` list and `INSERT INTO t (…)`
  shows only those tables' columns (alias as detail), above keywords, functions and table names whatever the case
  typed (`WHERE c` puts the `c…` columns above `CASE`/`CAST`), also when the `FROM` comes after the caret. Tables are
  recognised with aliases, quoted names, `schema.table`, `db.dbo.table` and Informix `db[@server]:owner.table`, only
  in the statement under the caret, ignoring strings and comments; inside a subquery its own tables come first, then
  the outer query's. With no table named yet (`SELECT |`) nothing changes. Columns that only contain the typed
  letters in the middle, and the catalog's table names, rank with the keywords, below one that starts with what was
  typed (`… = 1 AN` keeps `AND` above `quantity`, so Enter does not replace the keyword), and a whole keyword typed
  (`or`, `not`, `in`, `as`…) stays above every column, even one that starts with it (`notas`, `orders`) (#228).
- **Salida shows the newest run at the top** (#225): each run's line goes to the top, marked *última*, and the view
  returns to it; «✦ Corregir con IA» stays on the latest entry when it is an error. New *copiar todo* copies the whole
  log in the order shown. The 200-entry cap still drops the oldest.
- Supr on a selection that mixes rows already marked for deletion with unmarked ones now marks them all; only a
  selection of rows that are all marked is restored (before, each row was flipped).
- **Dependencies** (#224): the Dependabot updates of November land together: `actions/setup-java` 6, the npm group
  (13 packages, `@anthropic-ai/sdk` 1.3 among them) and the cargo group (22 crates: `rust_xlsxwriter` 0.102, `mysql`
  28, `rusqlite` 0.41, `zip` 9, `calamine` 0.37, `russh` 0.65, `base64` 0.23, `getrandom` 0.4, `parking_lot` 0.13,
  `windows-sys` 0.61…). An Excel export that cannot create its temporary file now fails with the reason (the crate
  used to panic there).

### Fixed
- MCP: protected columns no longer reach an assistant through rows the server serialises: SQL Server's `FOR JSON` /
  `FOR XML` over a table with protected columns and PostgreSQL's `table_to_xml` / `query_to_xml` family are refused,
  and a JSON or XML value keyed by a protected column comes back as `[oculto]` (#234).
- In-app AI: «Corregir con IA» no longer sends row values inside the server error. Unless the connection's AI level is
  «Lectura» or above, PostgreSQL's `Detalle:` / `Contexto:` lines (a whole failing row, a key's value) are left out and
  the values quoted by duplicate-key and conversion errors (MySQL, MariaDB, SQL Server, PostgreSQL) become «valor
  omitido»; the panel and Ajustes › IA say so (#235).
- Export to SQL INSERT: «Tabla de destino» keeps the table's quotes (`"Ventas 2024"`, `` `order` ``,
  `public."Clientes"`) and takes the query's own FROM, not one inside parentheses (`extract(year FROM fecha)`), a
  string or a comment, both in «Exportar…» and «Exportar selección…» (#238).
- «Exportar selección…» to SQL INSERT quotes the column names with the connection's driver, as the export of the whole
  result does: over ODBC to MySQL/MariaDB it writes `` `id` `` instead of `"id"`, which those servers rejected (#239).
- Salida: the «ÚLTIMA» tag on the newest entry is readable in the light themes (4.6:1 or more, it was about 3:1 in
  Celer Claro, Sand and Alto contraste claro) (#237).
- «Exportar selección…»: the dialog says «la fila seleccionada» for one row and names the columns actually written
  (all of the grid's, or only the selected ones) instead of «las 1 filas» with the grid's columns (#236).
- Pending changes bar: Gib in the status bar no longer covers the right end of «Revisar y guardar» and swallows
  clicks there; the bar keeps its buttons clear of him while he is shown (#231).
- Informix over JDBC: when «Detener» has to cut and reopen the connection, the error now says that the open
  transaction and the session's SET went with it, instead of later statements autocommitting in silence (#229).
- A console that switched to another database no longer leaves its connection to the next session: a new console of
  a connection with no default database (and every ODBC session) starts in the connection's own database (#233).
- «Probar conexión» on SQL Server with a database that does not exist says so, instead of the wrong-password hint
  (#240).
- «Probar conexión» on Informix (DRDA and JDBC) with a database that does not exist marks «Inicio de sesión» as OK
  and «Base de datos» as failed, with the database hint also over DRDA (#241).
- Deleting a connection with open consoles closes their connections on the server, as «Desconectar» does, instead of
  leaving them logged in for up to 5 minutes (#242).
- «URL JDBC» reads Connector/J's `address=(host=…)(port=…)` and `(host=…,port=…)` hosts and mssql-jdbc's `{…}`-quoted
  values (with `;` inside) into the right fields, instead of filling the server with the raw text (#243).
- Loading the next page of a console result (the button or scrolling to the end) no longer drops the grid's
  selection: the selected cell or picked rows stay selected.
- «Exportar selección…» with a binary value over 4 KB in the selected rows stops with a message to export the whole
  result, instead of writing the grid's cut `0x…` preview (text in the binary column of an SQL INSERT, or a cut value
  in CSV/JSON). Exporting a query on SQL Server or over ODBC now writes binary values over 4 KB
  whole instead of cut to the first 4 KB (#230).
- **Excel export writes dates as dates** (#224): DATE, DATETIME/TIMESTAMP and TIME columns land as Excel dates with a
  `yyyy-mm-dd` / `yyyy-mm-dd hh:mm:ss` / `hh:mm:ss` format (milliseconds kept), so they sort, filter and compute in
  Excel; a value Excel cannot hold exactly (a time zone, more than milliseconds, before March 1900) stays text. Importing
  such a sheet keeps the milliseconds.
- **Row history: the range line says why the read starts where it does** (#217): «Lo anterior ya no está en los logs»
  only when the read starts at the oldest log on disk; a table created after log M says the read starts after it and
  that the older logs are still on disk without its changes, and after Informix's fast recovery the line says the
  creation time was rewritten. The core reports the reason as data (`startReason`); the texts of a read cut short are
  unchanged.
- **Engine tests no longer restart the shared Informix server** (#216): when the CDC reader probe of
  `informix_jdbc_row_history` does not read a short history whole, the test switches the logical log and retries (five
  rounds, with a growing pause), then fails naming each probe's log and result; a history read whose reader stopped at
  the current log's tail is asked again after a log switch too. Only a container the run owns (`CELER_INFORMIX_KILLABLE=1`
  with `CELER_INFORMIX_CONTAINER`, as in `engines.yml`) may still be restarted.
- **The pointer no longer disappears in the file dialogs on Windows** (#220): the system's open/save dialog shares
  the pointer's visibility with the Celer window and WebView2, and WebView2 runtimes that hide the pointer while
  typing (Windows' *Ocultar el puntero mientras se escribe*) and fail to show it again left it hidden, so it was
  invisible over the dialog (*Importar conexiones › Fichero de Celer…* from *Nuevo*, the explorer's ⋯ menu or the
  palette, opening a script, exporting connections or results, importing data, themes and settings) and over the
  app after choosing or cancelling. Every native dialog now shows the pointer before it opens and gives it its
  shape back over the page after it.
- **An ODBC connection imported without passwords asks for its password** (#220): when the user is in the
  connection string (`UID=…`) rather than the *Usuario* field, connecting no longer fails the login without asking.

## [2.4.0] - 2026-10-14

### Added
- **Theme editor** (#107): *Ajustes › Editor de tema* (in the *General* group; also the *Editor de tema* button and the
  pencil on a custom theme in *Apariencia*, and *Editor de tema…* in the palette) makes a custom theme from any
  built-in one. Every token can be changed, grouped (surfaces, text, borders, accent, states, results grid, editor and
  syntax, explorer, Gib), with the UI and editor fonts, corner radius, results row height, shadows and animation
  speed; the whole interface shows it live, next to a sample of the explorer, tabs, editor, grid, a dialog and Gib. A
  contrast checker measures each text/background pair and warns below WCAG AA. Themes are created, duplicated,
  renamed, deleted, saved (*Guardar*, *Guardar y usar*, *Descartar cambios*), exported to and imported from a
  `.celer-theme.json` file (it carries its accent, so it looks the same on another machine; a damaged, hostile or
  newer file is refused with the reason), show next to the built-in ones and in the palette, and tear-off windows
  follow them. Leaving the editor with unsaved changes asks first. *Seguir al sistema* now picks the theme for the
  system's light mode and for its dark mode, custom themes included; exported settings carry the custom themes.
- **F6 / Shift+F6 move the focus between panels** (#110): explorer, editor, results and right panel in screen order,
  back to where the focus was in each, with a brief highlight; nothing happens while a dialog, the palette, a menu or
  the guide is open. Closing a panel that has the focus hands it to the active tab's editor or results.
- **Submenus in context menus** (#111): rows with › open a submenu on hover, → or Intro; ← or Esc go back; a submenu
  stays inside the window near its edges.
- Palette commands to import connections from a Celer file, from DBeaver or from DbVisualizer, and to export every
  connection.
- **Row history on Informix, from the logical logs** (#123): «Historial de la fila» in a table row's menu lists the
  row's changes still in the logs on disk, newest first: commit time, transaction (named by the log position of its
  commit, since the number in the log records is a reused slot), user, operation, and each column before → after, or
  the whole row at that moment. It is read through Informix's CDC API over a JDBC connection. Nothing is guessed: what
  stops it is said as «No se puede reconstruir: …» (database without log, RAW table, no `syscdcv1`, a user who may not
  use the CDC API, no primary key, a read-only connection that would need full row logging, a DRDA or Client SDK
  connection). A history that may miss something is labelled partial with the reason: the row existed before the
  oldest log, its key changed, a server error or a lost connection, the read was stopped, the server's CDC reader
  stalled, or the last value read is not the row's value now (updates of a table with only fixed-length columns made
  without full row logging never reach the CDC API, and the offer to turn it on says so for such a table). A read cut
  short shows how far it got and never says the row had no changes. When the table has no full row logging, which the
  CDC API requires, Celer offers to turn it on only for the read and off again, says so afterwards, and says when it
  could not (a later read puts it right). Other engines show the entry disabled with «No disponible en …».
- **Test data generator** (#172): «Generar datos de prueba…» in a table's menu (explorer and tab) and in the palette
  fills a table with realistic, valid rows on every engine. A generator per column is inferred from its type and its
  name (Spanish and English: names, e-mail, phone, address, city, postal code, country, company, NIF/CIF with their
  check letter, IBAN with its check digits, URL, user, password hash, description, price, quantity, status…) and can
  be changed: ranges, constant, sequence, weighted value list, regex-like pattern, expression of other columns, NULL
  ratio, or left to the server (identity, serial, computed, rowversion). NOT NULL, lengths, precision, simple CHECKs
  (IN, BETWEEN, comparisons), MySQL ENUM/SET and PostgreSQL enums, unique keys (also against the existing values of a
  table up to 200,000 rows; past that, or for a key of several columns, the dialog warns when a new value could
  repeat an existing one) and foreign keys (keys read from the referenced table; an empty one is offered to be filled first) are kept.
  Same seed and settings, same rows; Spanish data by default, English selectable; a 20-row preview. The rows go in
  through the import's pipeline (batched per dialect, one transaction on its own session, progress, rows/s, Cancelar
  rolls back; read-only connections refuse, production ones ask), or to a script in a new console (a .sql file past
  10,000 rows), or to CSV / JSON. 100,000 rows into PostgreSQL take a few seconds.

### Changed
- **Menus and panels reorganised, nothing removed** (#111, approved on 2026-10-12):
  - The top bar's explorer button is gone; the stripe button and Alt+1 toggle the explorer.
  - The right panel's header shows *Valor / Registro*, or the title of the tool that is open: *Historial*,
    *Biblioteca*, *Variables* and the assistant open from the stripe (Variables now has its button there) and their
    shortcuts.
  - One *Importar conexiones ›* submenu (fichero de Celer · DBeaver · DbVisualizer) in *Nuevo* and in the explorer's
    options menu; the explorer's background menu no longer repeats it.
  - Tables and views: *Abrir datos*, *Abrir estructura*, *Ver DDL* and the diagram on top, then *Generar SQL ›* (the
    eight *Generar …* entries) and *Comparar ›* (mark and compare data). *DDL en consola* is now the DDL tab's
    *Abrir en consola*, which opens on the table's database.
  - Result cells: *Copiar*, *Copiar con cabeceras*, *Copiar como ›* (CSV, JSON, Markdown, XML, INSERT, IN, WHERE) and
    *Filtrar ›*, each copying or filtering exactly as before.
  - Connection form: environment, *Solo lectura* and *Color* together in one *Entorno* row below engine, server,
    login and database.
  - *Ajustes* groups its sections as *General*, *Editor*, *Conexiones* and *IA y MCP*.
- **Motion and component styles are consistent** (#110): every transition and animation uses the motion tokens
  (`--motion-fast/normal/slow` and easings, Gib's own tempo), follows the theme's animation speed and *Animaciones* /
  the system's reduced motion (`dev/motion-check.ts` fails on a hard-coded duration). Panels slide in and out, tabs
  glide when one opens, closes or moves, toasts stack and leave smoothly, dialogs, menus and the palette animate on
  the way out too, and buttons share one hover and press feel. Text fields share one focus ring, menus and popovers
  one surface, badges and empty states one style, and the high-contrast themes get stronger focus rings and
  scrollbars. Every corner follows the radius tokens, so a theme's radius reaches every component.
- **Drag and drop looks the same everywhere** (#110): tabs, result columns, explorer rows and library scripts dim what
  is dragged, light up where it can be dropped and show the same ghost card under the pointer.
- **Context menus show shortcuts consistently** (#110): the user's own shortcut for actions that are commands (it
  follows *Atajos de teclado*), every key in the same notation, and notes (an engine, "actual") apart from shortcuts.
- **Tearing a tab off is obvious** (#108): dragging a tab shows a ghost card (title, connection · database and the
  first lines of its SQL or its table) that follows the pointer over every Celer window. Outside them it becomes the
  dashed outline of the new window, at its real size and exactly where it will open (kept inside the screen, at any
  Windows scaling and on the monitor under the pointer), with «Soltar para abrir en una ventana nueva» at its top.
  Over another Celer window, or within the tab bar, a line shows where the tab will land. Esc cancels the drag and the
  tab stays. The tab menu says «Abrir en ventana nueva», the tab's tooltip mentions dragging, the first time a window
  has two tabs Gib (or a notice) says so once, and the new window grows into place. The console keeps its session
  when it moves, as before.
- Import: a value written as the grid shows bytes (`0x…`) goes into a binary column as those bytes (PostgreSQL,
  MySQL/MariaDB, SQL Server, SQLite), not as the text "0x…".

### Fixed
- **Dragging the tab of a console with a large script** (#209): the drag sent the console's whole SQL to every Celer
  window as the card's preview; it now sends only the few lines the card shows.
- **Back from «Generar antes datos de …»** (#208): after filling the referenced table first, the child table's test
  data dialog came back with *Filas*, *Semilla* and every generator reset. It now comes back as it was left (rows,
  seed, data language, output, view and each column's generator), with the parent's keys now available.
- **A stray click or Esc no longer cancels a running insert** (#186): while *Generar datos de prueba…* or *Importar
  datos* was inserting, a click outside the dialog (coming back to the window, say) or Esc cancelled the run and rolled
  back the whole transaction. Now only the dialog's *Cancelar* / *Detener* button stops it, as in *Exportar*.
- **Large test-data exports and scripts** (#185): a JSON (or CSV, or `.sql` script) of up to 1,000,000 rows of a wide
  table failed with «Invalid string length» once every row had been generated, because the whole file was built as
  one string. The rows now go to the file a chunk at a time, under a temporary `.celer-part` name that takes the
  file's name at the end, so a cancelled or failed run leaves no half-written file and keeps the one it would replace.
- **Test data dialog on a large table with unique columns** (#184): every change in *Generar datos de prueba…* (a
  pattern, a range, the NULL %) rebuilt the sets of up to 200,000 existing values per unique column through the
  dialog's reactive state, so each keystroke froze the window for a fraction of a second or more and the memory stayed
  in use after closing it. The existing values are now indexed once per table read and released with the dialog.
- **Row history right after Informix starts** (#206): about 90 s after a start, the server's start-up tasks write to
  the log and its CDC reader stops where it meets them, for minutes. A history read then was partial and blamed an
  earlier read, and Celer kept skipping that point of the log for the rest of the session even once the server read
  past it again. The reason now names both causes and says to read again later, and a stop found by one read is
  trusted for five minutes only. The engine test waits for those tasks, reads each history on its own connection as
  the app does, and restarts the Informix container only when its CDC reader does not read a short history whole.
- **Row history of a table rebuilt by Informix's fast recovery** (#123): when the server stopped uncleanly (a crash, a
  killed process) before the checkpoint that followed a table's creation, fast recovery recreates the table on start
  and stamps that moment as its creation time. The history took it as the real one and left out the row's own insert
  and updates as «de una tabla borrada que tenía el mismo número de partición», then said the row had no changes. A
  creation time that falls between the server's start and its on-line mode is now recognised as the recovery's: the
  changes before it still are not shown, since in the log they cannot be told from those of a dropped table that had
  the same partition number, but the history is marked partial with the true reason, never says they were a dropped
  table's, that the row had no changes or where it began. Changes made after the recovery are shown as usual.
- **Two row-history reads of one table at once** (#205): when two windows read the history of rows of the same
  table, the first to end turned full row logging off while the other was still reading. It now stays on until the
  last of them ends, which turns it off once and says so.
- **Row history on servers that share a name** (#202): the note of tables Celer turned full row logging on for was
  kept by server name (DBSERVERNAME) and table only, so an entry left over from one server could make Celer turn off
  full row logging that a DBA had set on another server with the same name. The note now also carries the server's
  address; older entries without it match no server.
- **Row history through an SSH tunnel** (#180): *Historial de la fila* on an Informix JDBC connection with an SSH
  tunnel connected straight to the configured host, which only the bastion reaches, and failed with a misleading
  «revisa servidor, puerto» error. It now goes through the connection's tunnel, as its sessions do, and runs the
  connection's startup script on every connection it opens.
- **Saving a large test-data script or export** (#207): writing the file ran on the app's main thread, so every
  window froze while a script of a million rows was saved. Reading and saving text files now run in the background.
- **Test data CSV in Excel** (#204): *Generar datos de prueba…* saved CSV with a comma and no UTF-8 BOM, so Excel
  showed accented text garbled. It now uses the delimiter and BOM of *Exportar* (the BOM is on by default).
- **Test data on a generic ODBC engine Celer does not recognise** (#203): opening the dialog on a child table read
  every key of the parent table into memory (the query had no row limit for that engine). At most the usual sample
  is read now, on every engine, and the rest of the result is discarded.
- **Test data over generic ODBC to MySQL / MariaDB ENUM columns** (#181): the ODBC driver names an ENUM column only
  `enum`, so it got values outside its list; MariaDB Connector/ODBC turned the refusal into a warning with no rows
  inserted, and the dialog said the rows were in. The ENUM and SET values are now read from the catalog, and an
  insert the server answers with fewer rows than were sent stops the dialog and undoes everything, with the server's
  message.
- **Test data on Informix multi-field INTERVAL columns** (#182): an `INTERVAL HOUR TO MINUTE`, `DAY TO SECOND` or
  `YEAR TO MONTH` column got the constant `'1'`, which Informix rejects, so the whole insert was undone. The proposed
  value is now written in the column's fields (`'1:00'`, `'1 00:00:00'`, `'1-00'`).
- **SQLite INTEGER PRIMARY KEY shown as NOT NULL** (#192): a table's `INTEGER PRIMARY KEY` (the rowid alias, which
  never holds NULL: a NULL there takes the next rowid) was reported as nullable, so the structure view showed it as
  «null», schema comparison saw and scripted the key without NOT NULL, the diagram and table docs listed it as
  nullable and the test data dialog gave it a «NULL» badge. It is now reported as NOT NULL everywhere.
- **Test data on SQL Server CHECKs with `N'…'` literals** (#183): `CHECK (b IN (N'x', N'y'))` was not read, so the
  column got free text and the insert failed on the CHECK. The `N` prefix is now skipped and the value list is proposed.
- **SQLite `INTEGER PRIMARY KEY DESC`** (#201): SQLite does not make such a column the rowid alias, but Celer took it
  for an auto-filled key, so the test data generator left it out and the insert failed on its NOT NULL. It is now an
  ordinary key that gets values (a table-level `PRIMARY KEY (x DESC)` is still the alias).
- **Test data with negative CHECK bounds** (#200): PostgreSQL stores `x BETWEEN -10 AND 10` as `'-10'::integer` and
  MySQL 8 as `-(10)`, which the generator did not read, so it proposed values outside the range. Both forms are now
  read, as on MariaDB, SQL Server, Informix and SQLite.
- **Test data on PostgreSQL domain columns** (#199): a column of a domain was generated from the domain's name alone,
  so a domain over `varchar(4)`, or one with `NOT NULL` or a `CHECK`, got values the server rejected. The generator
  now works from the domain's base type and its modifiers, keeps its NOT NULL and reads its CHECK like a table's.
- **Test data on MySQL / MariaDB BIT(n) and spatial columns** (#198): a `BIT(8)` column now gets integers that fit in
  its bits (0 to 255) instead of text the server rejected, and a `GEOMETRY`, `POINT`, `POLYGON`… column is left NULL
  (or stops the dialog when it is required), since Celer does not generate spatial values.
- **Test data and import on MyISAM / Aria tables** (#197): these MySQL and MariaDB engines take no transactions, so
  the rows written before a failure or a cancel stay in the table, yet the message said nothing had been inserted.
  Both dialogs now warn before inserting into such a table, and afterwards say that rows may remain (at least how
  many) and reload the table's tabs.
- **Test data sequences past their type's range** (#196): a sequence on an integer key that started after a value near
  the type's maximum (a SMALLINT, a TINYINT UNSIGNED) ran past it, and the server undid the whole insert. The dialog
  now stops it beforehand with the value it would reach and the type's limit. On SQLite, whose integers always take
  8 bytes, the declared type no longer limits the range.
- **Test data on MariaDB JSON columns** (#179): MariaDB stores JSON as LONGTEXT with a `json_valid()` CHECK, so the
  generator proposed plain text and the server rejected the whole insert. A column behind `json_valid()` (or SQL
  Server's `ISJSON(…) = 1`) now gets the JSON generator, as on MySQL and PostgreSQL.
- **MySQL 8 columns with `DEFAULT CURRENT_TIMESTAMP`** (#178): MySQL marks them `DEFAULT_GENERATED`, and Celer took
  them for computed columns. A data comparison's sync script now updates their differences, and the test data
  generator gives them values; only `AUTO_INCREMENT` and `VIRTUAL` / `STORED` generated columns are left to the server.
- **Test data with a NULL already in a unique column** (#195): on SQL Server and Informix, where a unique column takes
  one NULL, a table that already held it could get a second one from the generator (NULL % above 0), and the whole
  insert was undone. The existing NULL is now read with the other values and no new one is generated; a column set to
  *NULL* says it has no room left.
- **Test data on Informix, every column left to the server** (#194): a table such as `(id SERIAL PRIMARY KEY)` got
  `INSERT … DEFAULT VALUES`, a syntax error on Informix. Each row now writes 0 in the SERIAL (or NULL in a nullable
  column without a default), in *Insertar* and in *Script SQL*; a table with neither is stopped in the dialog.
- **Shortcuts behind a dialog** (#193): with a dialog open (test data, row history, import, export…), Ctrl+W,
  Ctrl+Tab, F5 and the other workspace shortcuts acted on the tabs behind it. They now wait until it closes; Esc and
  the dialog's own keys still work.
- **Test data and import keep unsaved edits** (#177): *Insertar* in *Generar datos de prueba…* and a CSV/Excel import
  reloaded every open tab of the table, throwing away its unsaved edits, deletions and new rows. A tab with pending
  changes is now left as it is, with a notice whose *Recargar* asks first, as F5 does.
- **Theme contrast** (#176): error text in Fjord was hard to read on dialogs (2.46:1); every built-in theme's red,
  table numbers, strings and comments now reach WCAG AA where they are shown.
- **Tear-off outline** (#108): dragged into the lower part of a large screen, the outline hung off the screen with its
  label while the window opened somewhere else; both now come from the same frame. The window opens where the
  button was let go, not where the pointer is a moment later. At 150 % and other scales the pointer stays on the
  outline's tab, and moved onto a monitor with another scale the outline keeps the size of the window that will open.
- **Theme editor**: a saved theme reopens in the editor (drafts no longer throw DataCloneError on store proxies).
- SQLite: only the rowid alias (a single `INTEGER PRIMARY KEY` on a rowid table) counts as filled by the server.
  `INT PRIMARY KEY`, `BIGINT PRIMARY KEY`, the columns of a composite key and the key of a WITHOUT ROWID table were
  marked «auto», so the grid's new rows, the import and the test data generator left them out (#172).

## [2.3.0] - 2026-10-12

### Added
- **Own data folder in any build**: `--data-dir <folder>` (or `CELER_DATA_DIR`) makes the portable or installed app keep
  its connections, settings, history and library there, with its own WebView2 profile and credential store entries,
  next to an installed Celer without touching it (a portable copy on a USB stick; the release smoke test).
- **SSH tunnels** (#115): «Túnel SSH» in the connection form reaches PostgreSQL, MySQL/MariaDB, SQL Server and Informix
  (DRDA and JDBC) through a bastion, with a password, a private key (file or pasted, OpenSSH/PEM/PuTTY, with its
  passphrase) or the SSH agent (Pageant, the OpenSSH agent of Windows, ssh-agent), and optional jump hosts. The Rust
  core forwards a local port (one tunnel per connection, shared by its sessions) and rebuilds it when the bastion
  drops: the next query reconnects through the session guard. An unknown host key is shown with its fingerprint and
  «Confiar en esta clave», and a changed one is refused. «Probar conexión» reports the SSH step and the forward apart
  from the database's. The SSH password, passphrase and key go to the OS credential store (long keys in parts), never
  to connections.json; exports carry only the tunnel's settings, and DBeaver/DbVisualizer imports bring them too.
  Hidden, with a note why, for SQLite and ODBC.
- **Export connections with their passwords** (#101): «Exportar» opens a dialog with «Incluir contraseñas», off by
  default (the file is then exactly the v1 file as before). With it on, a passphrase typed twice seals every secret
  (database password, SSH password, passphrase and pasted key, secret entries of the ODBC string and "Parámetros
  extra") with Argon2id + AES-256-GCM in the Rust core, so the secrets never reach the interface on export; the file
  (format v2) says on top that it carries encrypted passwords. «Sin cifrar» exists only behind an explicit warning.
  Importing a v2 file asks for the passphrase, refuses a wrong one without importing any secret (try again, or import
  without passwords), and saves the secrets to the OS credential store, never to connections.json. v1 files import as
  before.
- **«Mantener viva la conexión»** (advanced options of a connection, off by default): the minutes after which the
  server ends idle sessions; Celer checks idle sessions a bit before (80 %), so they are not cut (#97).
- **MCP from Claude Code inside WSL** (#124): Settings › IA y MCP › "Claude Code en WSL" lists the installed distros,
  whether Windows interop is on in each and where Claude Code is, and shows the `claude mcp add` command with
  `celer.exe` as the distro sees it (`/mnt/c/…`, honouring a custom `automount.root`). "Registrar en WSL" shows that
  command, asks for confirmation, runs it inside the distro and then reads the distro's `~/.claude.json` to confirm
  it; a registration that points to an old path of Celer is flagged with "Volver a registrar". The WSL client is the
  same Windows process (interop stdio), so it gets the same per-connection levels, masking, limits and audit. Claude
  Code on Windows also shows whether it is registered.
- **The MCP audit log records the client** (#124): Windows or WSL and the distro, and the client program
  (`claude-code`…), shown in Settings › IA y MCP.
- **MCP indicator in the status bar** (#124): «MCP · Windows + WSL (Ubuntu)» while MCP is on, with the registered
  clients, the last call and a warning for an old registration in its tooltip. Hidden while MCP is off. A click shows
  «Actividad de la IA» (#100): the last calls of the audit log, and the way to Settings › IA y MCP.
- **The AI can act in the app** (#100): Settings › IA y MCP › "Controlar la aplicación" (off by default; sub-switches
  "Abrir pestañas", "Escribir en la biblioteca", "Ejecutar lo que abre") adds MCP tools that work with the running
  Celer through a local channel: `get_app_state` (windows and tabs, limited by each connection's level),
  `list_library` / `get_library_script` / `add_library_script`, `open_console` (SQL written; run only when allowed and
  within the connection's level, through the same read filter and masking as `run_query`), `open_table` (with filter
  and order), `open_object` and `open_er_diagram`. With it off none of them is listed; with Celer closed they say so.
  Every action is in the audit log. Tabs the AI opens carry a ✦ badge («Abierto por la IA · hace N min») and a short
  highlight, a notice says what was opened and where with «Ir», and the focus is never taken: while the user types
  the tab opens in the background, and a Celer window in the background flashes its taskbar button. Scripts the AI
  adds to the library show the badge and their notes.
- **Script library as a working tool** (#99):
  - **«Ejecutar en…»** (Shift+Enter, a button on each script, its menu and the palette) picks where a script runs
    without changing the connection it was saved with: a connection and, where the engine has them, a database (the
    schema on MySQL and MariaDB) and, on PostgreSQL, a schema put first in that console's `search_path`. Several
    targets run one after the other, one console per target with its results in its own tab; production and "no
    WHERE" confirmations are asked per target and the parameters once. A target database that cannot be opened runs
    nothing there. "Solo abrir" opens the consoles without running. The last targets are offered again next time.
  - Scripts get a **description** (under the name, in the tooltip and in «Ejecutar en…»), an optional **engine**
    («Genérico / SQL estándar» included) and **parameters** with a default value and a description: the parameters
    prompt comes pre-filled with the default (or the value last typed in that console) and explains each field.
  - **Favourites and recent** at the top of the panel (a star on each script; the five last used), and the search
    also looks in the description.
  - Multi-statement scripts say what runs: «Abrir y ejecutar todo (3 sentencias)»; to run one statement, open it and
    press Ctrl+Enter on it.
  - The library file moves to version 3; older files and `.sql` bundles load unchanged, and bundles now carry the
    description, engine and parameters (favourites and targets stay on each machine).
- **Engine compatibility at a glance** (#113): library scripts, your templates and history entries show the icons of
  the engines they are written for (or «SQL estándar»), guessed from the SQL's dialect (TOP, GETDATE(), brackets,
  ILIKE, `::`, backticks, FIRST/SKIP, NVL, PRAGMA, LIMIT…) or from the connection they were saved or run with, and
  settable by hand («Genérico / SQL estándar» included). A mismatch with the active console's engine shows in yellow;
  generic ODBC is never flagged. «Solo los compatibles con esta conexión» filters the library, the history and the
  template settings, and other-engine templates sink in the editor's suggestions. «Ejecutar en…» warns per target and
  asks before running a script marked or written for another engine.
- **Variables** (#118): values written as `${name}` in consoles and library scripts, defined per console, per
  connection or globally (the console's value wins, then the connection's, then the global one), edited in the new
  «Variables» tab of the right panel (Alt+9), completed in the editor after `${` and shown on hover. Numbers, NULL and
  booleans go in as they are and the rest quoted, or as raw SQL when marked; strings and comments are never touched,
  and a name without a value is still asked for like a parameter. The same library script run on another connection
  («Ejecutar en…» shows them per target) takes that connection's values. The history and the MCP audit log keep the
  SQL actually sent, the MCP tools substitute the connection's and global variables too, and the AI assistant gets the
  names, with their values only where the connection lets the AI read data. `${name}` is now also found on Informix,
  where braces start a comment.
- **Features an engine lacks are greyed out** with «No disponible en <motor>» instead of failing on click (one support
  table): the execution plan (not on Informix or generic ODBC), the real plan (PostgreSQL and MariaDB), server
  activity (not on SQLite or generic ODBC), and the E-R diagram and schema comparison (not on generic ODBC), in the
  console's toolbar, the explorer's menus, the palette and the shortcuts.
- **Compare any two results** (#119): «Comparar con…» in the results bar (and «Comparar resultado con…» in the
  palette) sets the result on show against another one: a result or pinned result of the same console, of another
  console or another connection, or the rows a table tab has loaded. Rows are matched by the primary key when a side
  is a table (a table tab, or a plain `SELECT … FROM table`), else by a unique column, or by the key columns chosen
  (several at once, or the whole row). The comparison shows A and B with their console and connection, counts
  (equal, changed, only in A, only in B), changed cells marked with A's value on hover, «Solo diferencias» to list
  only what differs, «Intercambiar» and an export of what is on show to CSV or JSON (a state column and, for each
  changed column, its value in A). Values are compared by what they mean, so the same data from two engines matches
  (12.50 and 12.5, true and 1, `2024-03-15T00:00:00` and `2024-03-15`). It works on the loaded rows: when a side has
  more, the view says so and offers «Cargar todo»; at most 200,000 rows per side are compared. «Fijar resultado» is
  also in the palette, and a result pinned before all its pages arrived says so.
- **Excel import with types, header row and range** (#120): the import wizard finds the header row of a sheet
  (skipping a title or notes above it; any row can be chosen, or none) and takes a cell range (`B3:F200`, `B3:F`,
  `B:F`). Dates, numbers and booleans arrive with their type and are written for each column's type (a date-time into
  a DATE keeps the date, a serial number into a date column is a date, no text round trip that breaks decimals);
  mapping, examples, required-column warnings and the single transaction are the same as for CSV. The sheet is read
  by the core with progress and «Cancelar», and imported in chunks, so a 100,000-row workbook never sits in the window
  as text.
- **Paste from Excel** (#120): Ctrl+V (or «Pegar celdas copiadas de Excel») in the import wizard imports the copied
  cells the same way (header found, Spanish formats such as `1.234,50`, `15/03/2024` or `VERDADERO` read as numbers,
  dates and booleans). In the table viewer, Ctrl+V pastes the block from the active cell as pending edits, with new
  rows past the last one.
- **Open manual transactions are timed and never left behind** (#116). In Manual mode the console shows
  «Transacción abierta · N min · M sentencias» next to Commit/Rollback, and its tab a «TX N min» badge, amber after
  the first threshold and red after the second (1 min / 5 min by default, 30 s / 2 min on production; *Ajustes ›
  Seguridad › Transacciones manuales*). Past the red one Gib (or a notice, when he is off) reminds you without taking
  the focus, and again each time that much more goes by. The status bar lists this window's open transactions; a
  click goes to the console. Closing a console or a window, disconnecting, deleting the connection, changing the
  console's connection or database, going back to Auto or quitting with a transaction open asks Commit / Rollback /
  Cancelar, and Celer never commits on its own: a session closed with a transaction still open is rolled back first
  (the generic ODBC and IBM CLI drivers and the Informix JDBC bridge are now told so; the other engines' servers undo
  it when the connection goes), checked live on every engine.
- **Environments: the whole window wears the connection's colour** (#117). Each connection has an environment
  (Desarrollo, Pruebas, Preproducción, Producción, or a name and colour of your own) chosen in its form. Its consoles
  and tables get a coloured band on top and a chip with icon and label (not only colour) in the toolbar and the status
  bar; its tabs, its explorer node and the same consoles in other windows wear the same colour, production red and
  preproduction amber by default, with contrast checked in every theme including high contrast. Production keeps its
  confirmations, and the form suggests read-only and explains the stricter transaction warnings. A connection saved
  as production before is Producción, read from connections.json as it was (the file changes only when the
  connection is saved again); DBeaver's dev/test/prod types come in as the same environments, and the MCP server
  lists each connection's environment.
- **Settings reviewed and extended** (#106). Ajustes has a search box that finds any setting by name and takes you to it,
  «Restablecer sección» on every section (with undo), and «Exportar ajustes…» / «Importar ajustes…» as JSON (an import
  applies only the keys it understands, with valid values, and lists the rest). New settings, all applied without a
  restart:
  - Editor: font family, tab size and spaces or tabs, word wrap, line numbers, autocomplete on/off and its delay, and
    keyword case (completion and «Formatear SQL»).
  - Resultados: NULL text, dates as sent or day/month/year, numbers with a thousands separator, characters drawn per
    cell and what Ctrl+C copies (TSV, TSV with headers, CSV, Markdown, JSON). Display only: copies, exports and edits
    keep the server's value.
  - Ejecución: a default query timeout, enforced by the core through each driver's own cancel (the «Detener» path), so
    it works the same on PostgreSQL, MySQL, MariaDB, SQL Server, Informix (DRDA and JDBC), SQLite and ODBC; and the
    transaction mode new consoles start in.
  - Ventana y pestañas: restore the last session's tabs and windows on start (or not), and whether opening a table
    already open goes to its tab or opens another.
  - Historial: queries and days kept (applied by the core, the file is trimmed at once) and «Vaciar historial».
  - Avisos: how long notices stay, and a desktop notification when a query longer than N seconds ends while Celer is in
    the background.
  Settings files from earlier versions load unchanged; new keys take their defaults, which keep today's behaviour.
- **Local error log** (#122): Ayuda › Registro de errores (a new **?** button in the left bar, and the palette) lists
  Rust panics, driver errors of every engine, unhandled interface errors and failed calls to the core, with time,
  version, area and stack, and can copy them, show the file in its folder and clear them. Entries are scrubbed before
  they are written (SQL text, quoted values, passwords, connection strings, hosts and IPs, paths with the user name);
  the file (`<data>/logs/errors.log`) rotates at 256 KB. Nothing is sent anywhere. An unexpected interface error now
  shows a notice that points to the log.
- **Reportar / Sugerir** (#112): a window to report a bug or suggest an improvement on Celer's GitHub, from Ayuda, the
  palette, the status bar and the notice after an unexpected error. A bug carries what happened, what was expected and
  the steps, plus the version, system, theme and the active connection's engine and driver (never host, user, database
  or data) and, if ticked, the last entries of the error log; an idea carries what, why and the area. Screenshot of the
  window in one click, paste or drag images, and mark them with a rectangle or an arrow or pixelate what must not be
  seen. A preview shows exactly what will be sent; «Abrir en GitHub» opens a prefilled issue form (labels `bug` or
  `enhancement` plus `status:triage`) that the user submits, with the images saved in the data folder and the first one
  copied. Drafts are kept offline and «Mis reportes» lists the reports sent, with their links. The issue forms in
  `.github/ISSUE_TEMPLATE` match the window's fields, and CONTRIBUTING.md describes the triage flow
  (`status:triage` → `status:ready`).
- **Reports sent with your GitHub account** (#112): «Enviar con mi cuenta de GitHub» in the report preview keeps a
  GitHub token (classic, `public_repo`) in the OS credential store, never in a file, and never shows it again. With it
  saved, «Enviar a GitHub» creates the issue through the GitHub API with the same text the form would get (GitHub drops
  the labels for accounts without triage rights), and the report goes to «Mis reportes» with its real link; images,
  which the API cannot attach, are saved and the first copied, and the new issue opens in the browser to add them. A
  failure (bad or expired token, missing permission, rate limit, no connection) says what to do and keeps the draft;
  «Abrir en GitHub» works as before.
- **Gib reacts to what happens, and only as much as you want** (#104): a long query that finally works, an error (and
  a run of them), an empty result (he scratches his head), a big export, a connection that drops or comes back, the
  first query of the day, two hours without a break, Friday afternoon (careful on production) and late nights. Idle
  activities only when you are really idle (no typing, nothing running, no dialog, palette or menu), rarer and varied.
  Every Gib can be petted (the cursor resting on him) and poked (a click; three make him grumpy), and his eyes follow
  the cursor; empty states have their own Gib (waiting at his laptop in a new console, puzzled by an empty result or a
  search that finds nothing, greeting you just out of bed late at night) and he thinks along while the AI answers.
  *Ajustes › Apariencia › Gib* gathers everything: on/off, how often (at most 3, 8 or 16 messages an hour, never a
  sound or the focus), reactions, idle activities, tips, eye tracking and where he appears (status bar, empty states
  and AI, start-up, waits and dialogs). The old *Compañero* setting is carried over.
- **Your own Gib** (#105): *Ajustes › Apariencia › Gib* has a live preview and sets his colour (the classic black tie,
  the accent colour, which follows it, or any colour), accessories (cap, glasses, headphones, scarf: layers on every
  pose that move with his head and leave his eyes alone), the name he uses in his messages and the palette (default
  «Gib») and the companion's pose (standing, Monday, head only, with the laptop). The look applies to every Gib in the
  app; the lab takes `acc=` and `tint=` to check the eyes with each accessory.

### Changed
- **The E-R diagram reads a schema's foreign keys in one catalog query** (#98) instead of asking table by table: the
  diagram of one table no longer shows «Buscando las relaciones de … n/1557» on large schemas. On a 1,500-table
  Informix schema it opens in about 0.1 s over JDBC and DRDA (about 6 s before on a local server, much more over a
  slow link); the whole-schema diagram reads its keys the same way. Every engine has its own query (PostgreSQL,
  MySQL/MariaDB, SQL Server, Informix, SQLite; `SQLForeignKeys` on generic ODBC), and the engine tests check it gives
  exactly the keys read table by table.
- **E-R diagram of a table on a generic ODBC connection**: it opens on the source's tables (it could not find a
  table folder before), and the explorer shows each table's foreign keys under «Claves foráneas».
- SQLite: a key declared as `REFERENCES t` without columns shows t's primary-key columns instead of nothing.
- **Recovering from a connection the server or a firewall dropped while idle takes about 1.5 s, not 10-12 s** (#97):
  a session idle for a minute is checked before use with a bounded round trip; if the connection does not answer in
  1.5 s and the session has nothing to lose, Celer opens another one at once instead of waiting for the system's TCP
  timeout (with a transaction, temporary tables or `SET` it still waits and says what was lost). Idle sessions are
  also checked when Celer's window gets focus. While the new connection opens, the tab's dot pulses amber and the
  running timer says «Reconectando…». Informix over JDBC logs in with `LOGINTIMEOUT` (8 s unless set). Measured on
  every engine (`*_silent_cut` and `*_kill_and_requery` engine tests); generic ODBC sources are checked with a
  catalog call now (before, a cut was only noticed by its error).
- **Moving a result column lifts the whole column** (#109): dragging a header picks up the column with its visible
  cells as a semi-transparent ghost with a shadow, and the other columns slide aside live to open the gap where it will
  land (no drop line any more). Near the edges the grid scrolls by itself; dropping lets the column settle into its
  place and Esc flies it back where it was. With "Animaciones: Reducidas" (or the system's reduced motion) the columns
  jump instead of sliding. Only the rows on screen are drawn, so it stays smooth on wide, long results.
- The settings dialog is split into one component per section (`src/components/settings/`), registered in
  `src/settingsSections.ts`, so new sections plug in without touching the dialog. «Editor y resultados» is now two
  sections, «Editor» and «Resultados».
- Esc in a confirmation shown over another dialog (Ajustes) closes only the confirmation.
- **Shorter texts in Settings** (Editor y resultados, Seguridad, IA y MCP, Drivers) and a tighter user guide: the
  explorer's multi-selection, quick connect, reconnection and column moving read in half the words; the guide gains
  *Historial* and *Exportar e importar* sections and names the *IA y MCP* and *Drivers* settings (#111).
- **Docs**: what each area of the app is for (`docs/ARCHITECTURE.md › Areas`), `STATUS.md` and `docs/ROADMAP.md`
  rewritten from what exists today and from the open issues, and the README lists several windows, connection
  organisation and every download Celer can make (#111, #121).

### Fixed
- Sessions: with session state (a transaction, a temporary table, a SET), the check before using a session idle for
  over a minute gives a silently dropped connection 10 s and then reports what was lost (`SESSION_LOST`), instead of
  hanging the console until the system gave up; «Detener» ends that wait at once. A dropped connection is closed in
  the background, so PostgreSQL no longer waits on it either (#143).
- SSH tunnels: TLS with certificate validation («Confiar en el certificado» off) works through a tunnel: PostgreSQL
  and SQL Server check the certificate against the database server's name instead of 127.0.0.1, which no
  certificate names; MySQL and MariaDB validate its chain (their driver cannot check another name). The form says so
  under the option (#141).
- SSH tunnels: an SSH password mistyped at the connect prompt is forgotten when the bastion refuses it, so the next
  connect asks again; and saving or deleting the SSH password in the properties replaces the one typed for the run,
  instead of the wrong one failing every connect until Celer restarted (#140).
- Connections: «Exportar» without «Incluir contraseñas» also leaves out the other secret entries of «Parámetros
  extra» and the ODBC string (`sslpassword=`, `Token=`, `api_key=`…), as the export with passwords already did (#162).
- Import from DBeaver/DbVisualizer: MySQL `sessionVariables` keep a quoted value with commas whole
  (`sql_mode='A,B'`), and a PostgreSQL `currentSchema` with spaces (`ventas, public`) is escaped in `options`, so the
  imported connection opens (#161).
- Import from DBeaver/DbVisualizer: a MySQL/MariaDB URL with `connectTimeout=0` or `socketTimeout=0` (no timeout
  in Connector/J) no longer becomes a 1-second timeout; the parameter is left out (#144).
- Windows: closing a window with a single tab at risk says «Puedes moverla…» / «Moverla a …» instead of the plural
  (#157).
- Variables: hovering a `${name}` inside a comment or string that spans several lines (a `/* … */` block) no longer
  shows a value, since nothing is substituted there (#156).
- Settings › Seguridad: a manual-transaction threshold below 0.5 min is saved as 0.5 min and the field shows the
  threshold in force, instead of saving 0 and showing «0 min» while the default applied (#155).
- Variables: renaming a variable to a name its scope already uses is refused with a notice, instead of silently
  replacing (and deleting) the other variable (#154).
- Variables and parameters: a value of true / false goes in as the engine takes it (1 / 0 on SQL Server, 't' / 'f'
  on Informix, and over ODBC as the server behind it), instead of a bare TRUE / FALSE those engines reject (#138).
- Library: «Ejecutar en…» with one target that reuses the script's open console runs the saved script, every
  statement, instead of that console's selection or unsaved text; when that console is still running something, a
  notice says so instead of doing nothing (#137).
- Result and data comparison: the «cambiadas», «solo en B» and «solo en A» chips reach 4.5:1 in every theme (they
  were below it in Sand, Celer Claro and, for «solo en A», Fjord) (#153).
- Transactions: the reminder of a long open transaction names the connection only when the console's title is not
  already the connection's name («Producción» (Producción) became «Producción») (#152).
- Quitting with a single open transaction in another window: the buttons read «Commit» and «Rollback», as with one
  window, instead of «Commit en todas» / «Rollback en todas» (#151).
- Gib: while his speech bubble is open, notices appear to the left of it instead of covering it in the bottom-right
  corner (#150).
- Connection dialog: the «Otro…» environment button sits in line with the other five instead of 8 px lower (#149).
- Library: on a short window (1024×640, or 1366×768 at 125 %) the «Ejecutar en…» dialog keeps its Cancelar and
  Ejecutar buttons inside it; the list of targets scrolls instead (#136).
- Reports: «Capturar la ventana» shows the window as it is on screen: a scrolled explorer no longer comes out empty,
  and a scrolled editor or result grid shows the lines and rows in view (with its header and row numbers where they
  are), instead of their top (#135).
- Tab bar: with many consoles in a manual transaction on a narrow window, a tab's «TX …» badge no longer sticks out
  over the next tab and the «+» button; a tab with a transaction keeps room for its badge and close button (the tab
  bar scrolls) and only its title gives way (#134).
- Console toolbar: with an open transaction on a console of a production connection, the connection and database
  pickers no longer spill past their buttons and under the environment chip; the transaction's label collapses to its
  icon on consoles narrower than 1100 px, and a squeezed picker cuts its name inside its own box with the chevron
  visible (#133).
- Status bar: with the environment chip, an open transaction, MCP or a selection's aggregates on a 1024–1366 px
  window, the items no longer overlap: the connection, the server version, the aggregates, the transaction and MCP
  shrink with an ellipsis, and below 1280 px the server version and below 1100 px the MCP label give way (#132).
- Transactions: a detached plan or result comparison no longer reminds of a console's open transaction (it kept doing
  so after the Commit); the window that owns the console is the one that reminds (#166).
- Transactions: closing a console, a window or Celer (or anything else that asks Commit or Rollback) while the console
  with the open transaction is still running a statement stops that statement first, as closing did in 2.2.0, and the
  dialog says so: it no longer waits for the statement to end, and «Commit» no longer includes it. On PostgreSQL,
  where stopping a statement (or any error) aborts the transaction, «Commit» now says that nothing can be saved and
  leaves it for a Rollback, instead of rolling it back in silence and reporting it confirmed (#147).
- Result comparison: looking up the primary key of a console's result no longer runs on the console's own session
  while its result is still loading (it uses a session of its own then), so on SQL Server the result and the
  comparison are no longer cut short at the first page and on MySQL, MariaDB and SQLite «Cargar todo» no longer fails;
  a SQL Server result closed by another operation now says so instead of looking complete (#131).
- History: «Consultas que se guardan» is what limits the history again: its size bound grows with the setting (about
  512 bytes per query, 4 MB at least) instead of a fixed 4 MB that kept only about 15,000 queries whatever the setting
  said; Ajustes › Historial and the guide say how very long queries count (#163).
- SSH tunnels: disconnecting, editing or deleting a tunnelled connection closes its tunnel (the SSH login on the
  bastion and the local port) as soon as its last connection through it ends, instead of leaving it open for up to
  about two and a half minutes (#164).
- SSH tunnels: when the bastion cannot reach the database host (a firewall, a wrong address), «Probar conexión» fails
  the forward step in 5 s and connecting fails in 15 s with what happened, instead of waiting about two minutes; an
  SSH login that stalls while authenticating, or a jump host that cannot reach the next one, is bounded too (#142).
- SQL Server: Detener and «Tiempo máximo de una consulta» cut the statement with ATTENTION and keep the connection, so
  an open transaction (manual mode, BEGIN TRAN) survives as in SSMS instead of being rolled back with a reconnect.
  Only a cut in the middle of a very long value still reopens the connection, and the next statement says what was
  lost (#146).
- Settings: a damaged settings.json is again reported when Celer starts («No se pudieron leer los ajustes», with
  where the copy was kept) instead of being set aside silently while every setting went back to its default (#145).
- Import: a spreadsheet with one value far from its data (a stray cell in column XFD or row 1,048,576) no longer
  closes Celer while it opens: a used area of more than 30 million cells is refused with «La hoja ocupa demasiadas
  celdas», where it is and how to clear it. .xlsb workbooks are read cell by cell too, with progress and «Cancelar»
  (#130).
- Informix: the guide and docs/DRIVERS.md list what DRDA changes in the values (a floating `DECIMAL(p)` arrives as a
  DOUBLE with about 15 significant digits, DATETIME fractions with 6 digits, `HOUR TO MINUTE` with seconds, BOOLEAN
  as 1/0) and recommend SQLI (JDBC) when exact floating decimals matter (#160).
- SQL Server: when a single INSERT, UPDATE, DELETE or MERGE fails, what it printed before the error (a trigger's
  PRINT before its RAISERROR) is shown before the error, as SSMS does; it was lost (#159).
- **SQL Server: an error raised while a result's rows are read fails the statement** (#129): a conversion that fails
  or a division by zero on row n (or in a later statement of the batch) was shown as a success with the rows read
  before it, an export wrote a truncated file and reported success, and a GO script went on with the next batches.
  Now the statement fails with SQL Server's message (and how many rows had arrived), the export fails and leaves no
  file, and the script stops at the failing batch, as on every other engine.
- MySQL: a `START TRANSACTION` or `BEGIN` written in a console with auto-commit on now shows the transaction as open (indicator, reminders on close), as it already did on MariaDB.
- **MySQL's transaction indicator follows the server** (#128): a script that fails after `START TRANSACTION` leaves the
  transaction shown as open (Commit/Rollback enabled, a warning before closing the console rolls it back), and so do
  `SET autocommit = 0` followed by a change in the same script and XA transactions; statements that commit implicitly
  (`ANALYZE TABLE`, `OPTIMIZE TABLE`…), a `ROLLBACK TO SAVEPOINT` behind a comment and a reconnection after a lost
  connection no longer leave it wrong. Celer asks MySQL 5.7+ for its transaction state instead of guessing it from
  the text of the statements.
- PostgreSQL: a foreign key to a partitioned table is listed once (#139), as pg_dump and `\d` show it: the copies
  PostgreSQL keeps for each partition no longer appear in the explorer's «claves foráneas», the E-R diagram (which drew
  the partitions as related tables) or the table's DDL, whose script now runs.
- SQLite: the E-R diagram draws a foreign key whose `REFERENCES` is written in another case than the table
  (`customers` for `Customers`) and the keys between tables of an attached database (#158); the explorer's «claves
  foráneas» open the right table, and a table of an attached database opened from the explorer reads that database's
  table instead of `main`'s.
- Imported connections: an SSH tunnel without a saved password asks for it when connecting (kept for the run only), and an ODBC connection with a user and no password asks for the password, so DbVisualizer imports connect without editing the form.
- **Importing from DBeaver and DbVisualizer reads the JDBC URL in full** (#102): both go through the same parser as
  «URL JDBC» in the connection form, so SSL/encryption and the certificate setting, `jdbc:ids` (Informix over DRDA),
  `jdbc:informix-sqli` without a port, SQL Server URLs with nothing after `//` (`serverName`, `instanceName`,
  `portNumber`, `databaseName`) and multi-host PostgreSQL/MySQL URLs (the first server, and a note about the others)
  come through. An empty host or database in the tool no longer hides the one in the URL, DBeaver's driver properties
  and SSL settings apply to every engine (not only Informix), `jdbc:odbc:<DSN>` becomes an ODBC connection, and the list
  says what was left out. dbvis.xml is read by Celer's own XML reader.
- **SQL Server `PRINT` and low-severity `RAISERROR` messages are shown** (#67): `PRINT 'hola'; SELECT 1` shows «hola»
  in the Output area next to the result, as SSMS does, and so do `RAISERROR('…', 0, 1) WITH NOWAIT` from a procedure,
  a trigger's `PRINT` after an `INSERT`, and a message sent after a result read in pages. Severity 11 and up still
  fails the batch as before. Celer now builds with a patched copy of `tiberius` that hands those messages over
  (`src-tauri/vendor/tiberius/PATCHES.md`).
- **Informix DRDA on Windows** (#124, #100): text values and catalog names no longer come back truncated or empty (the IBM CLI driver packs block indicators 4 bytes apiece).
- **Masking on generic ODBC sources** (#100, #124): column names are read from the ODBC catalog, so protected columns are hidden in expressions and filters too.
- **AI «ejecutar» on a connection that is still connecting** (#100): the console waits for the connection instead of failing with «Sin conexión».
- **Compare** (#119): «Cargar todo» while comparing a result with over 120,000 rows only in B no longer ends in a stack overflow that left the console on «Ejecutando…»; decimals written with a comma (Informix DRDA on Windows, `12,50`) equal their dot form.
- **Informix over DRDA on Windows** (#117, #119, #120): the IBM CLI driver's indicator arrays are read the way the driver wrote them (4 or 8 bytes per row, detected on each block), so names are no longer cut or padded with NULs and NULLs are no longer read as empty text.
- Result grid (#109): loading the rest of a very large result (200 columns, 100,000 rows) no longer freezes the window
  for about 700 ms per page, and pressing or dropping a column header no longer works the column's statistics out in
  one go, so dragging a header stays smooth.
- Importing a workbook whose title sits in column A above a table that starts in column B (#120) no longer adds an
  empty «columna A» to the columns and the mapping: without a range, the columns are those of the header row and
  the rows under it.
- DECIMAL and NUMERIC values read through ODBC or Informix DRDA keep a decimal point: IBM's CLI driver on a Spanish
  Windows wrote them with a comma (`12,50`), and Microsoft's old «SQL Server» ODBC driver without the leading zero
  (`.10`, `-.75`); both now read as plain numbers (`12.50`, `0.10`, `-0.75`).
- Closing a console or tab whose result was still open (a large query read in part) on an ODBC or Informix DRDA
  connection freed the statement after its connection, which could crash Celer; the statement is now freed first.
- Importing into an Informix table wrote multi-row `VALUES`, which Informix rejects; it now sends one INSERT per row
  in each batch, and dates go into Informix DATE columns as `MDY(…)` whatever DBDATE says.
- **Informix over DRDA on Windows: database names and the explorer** (#117). IBM's CLI driver on Windows writes
  32-bit lengths like on Linux and macOS, so names came back padded with invisible characters or empty, and an empty
  one made the explorer stop updating until Celer restarted (stale environment chips, a connection still shown
  connected and «Cargando…» after disconnecting). Names now read correctly, and an odd name from any driver can no
  longer stop the explorer.
- **Error log and reports** (#122, #112). The scrubber now also cleans the message at the head of UI error stacks, host
  names and host:port, SQL Server duplicate-key values, EXEC/WITH statements and MySQL's «Can't connect» text. «Adjuntar
  los últimos errores» is off unless you tick it (it starts ticked only on the report opened from an unexpected error),
  and «Capturar la ventana» leaves hidden tabs out so it works with many tabs open.
- **Browser preview**: a SELECT that finds no rows shows an empty grid with its columns, as every engine does,
  instead of «0 filas afectadas».
- **Gib's eyes, in every pose, mood and activity** (#103): the pupils are clipped to the eye whites and their movement
  is clamped to the room each pose's eyes have, so they never leave the eye (an error face used to shrink them towards
  the corner of the drawing and throw them off the face); the lids are flaps that slide down to close, so a blink
  always shuts the eye completely and a wide-open or happy face keeps a sliver of lid instead of losing it; every pose
  (standing, laptop, Monday, head only) now has lids, and its eyes and lids sit in the head group, so they move with the
  head. The animation lab (`#giblab?grid` in the dev server) shows every pose × mood × activity at once, at every size
  and theme, and `dev/gib-lab-shots.mjs --grid` captures it and checks the eyes' geometry.

## [2.2.0] - 2026-10-09

### Added
- **E-R diagram of one table and its relations**: "Diagrama de relaciones" in a table's menu, in its "Claves" tab and
  in the palette shows the table and the tables its foreign keys link it with, both ways (what it points to and what
  points to it), with the table's name in the title. "Ampliar un nivel" adds the tables related to all those on show,
  "+N" on a table adds only its own, a button on each card centres the diagram on that table (in the whole-schema
  diagram too, without reading it again), and "Todo el esquema" goes back to every table. To find what points to a
  table the keys of every table of its schema are read, but the columns only of the tables on show.
- **Reorder result columns by dragging their headers** (query results and table viewer): a line shows where the column
  will land and the grid scrolls by itself near its edges; Esc cancels the move. A click still selects the column and
  Shift+click selects several (dragging across headers to select them now needs Shift). Everything follows the order on
  screen: selection, keyboard, copy (all formats), search, the record view, cell editing and the export. «Restablecer
  orden de columnas» in the header menu goes back to the query's order, and a new result or a re-run starts with it.
- **Several rows at once in the explorer** (#92): Ctrl+click (Cmd+click on macOS) adds or removes a row, Shift+click
  selects a range in the order shown and Ctrl+Shift+click adds one; Shift+arrows and Shift+Home/End extend it from the
  keyboard, Ctrl+A selects every visible row of the focused one's kind (connections, folders, favourites, or objects
  of one kind such as tables) and Esc leaves the focused row alone. Selected rows get a tint and a bar on the left,
  the focused one also a ring, in every theme.
  - Connections and folders are selected together: connect, disconnect, favourite, export, copy names, move (dragging
    the selection, or "Mover a «carpeta»" in its menu), a new folder holding them, and delete with one confirmation
    («Eliminar 3 conexiones y 1 carpeta») and one undo. Connecting, disconnecting and exporting take what is inside the
    selected folders too.
  - Favourite shortcuts form their own selection: connect, disconnect, export, copy names, and Supr takes them out of
    the favourites (it never deletes the connections).
  - Database objects form theirs: copy names or full names, and generate a SELECT or SELECT COUNT(*) for each table
    or view (one console per connection); dragging them drops their names in the editor.
  - The menu of a selected row, Supr, Ctrl+C and Ctrl+Mayús+F act on the whole selection and say how many.

### Fixed
- **Library «Ejecutar en…»** (#99): a run on a connection that is still connecting waits for it instead of failing with «Sin conexión»; the multi-target summary no longer counts failed runs as executed.
- **IA activity list** (#100): the entries for app actions (open_table, add_library_script...) were invisible (a CSS class clash made them transparent).
- **Informix over DRDA on Windows** (#100): catalog names padded with NULs no longer break open_table, open_object and the E-R diagram.
- **E-R diagram on generic ODBC sources** (#100): no longer fails with «Aquí no hay una carpeta de tablas».
- **The console's find/replace panel** (Ctrl+F / Ctrl+H) stayed on top of dialogs, covering their fields until it was
  closed. Dialogs and menus now cover it, and the panel follows Celer's look in every theme: fields, buttons and the
  *mayúsculas / regexp / palabra completa* toggles, which light up when on (#88).
- **The update dialog** showed the release's download table as raw Markdown (`---`, pipes and links) and its buttons
  stuck out past the dialog's edges. The notes now end where the download section starts (the dialog already
  downloads the right package), a `---` rule draws as a line, and the buttons wrap to a second row when they do not
  fit (#89).
- **Result grid as one flat colour with reduced animations** (Settings › Animaciones "Reducidas", or "Como el sistema"
  on a Windows set for best performance): the grid read the theme's colours while they were in a transition and got
  each one shifted, so background, text and headers came out wrong. It now reads them without a transition.
- **E-R diagram: double click on a table** did nothing, although the hint said it opens it: the press already
  started panning and took the pointer, so the double click went to the canvas instead of the table. Panning now
  starts when the mouse moves, and a double click opens the table (the diagram closes; in a window of its own it
  stays, and the table opens in its Celer window, brought to the front).

## [2.1.1] - 2026-10-09

### Fixed
- **Informix over JDBC with DBeaver's Java** failed at once with "Java no arrancó el puente JDBC": that JRE has no base
  class-data archive, Java warned about it on the bridge's output and Celer read the warning as the bridge's answer.
  Java's own messages now go to its error output, and if anything else reaches the bridge's output the error shows it.

## [2.1.0] - 2026-10-09

### Added
- **Several windows** (desktop app):
  - **Ctrl+Shift+N** opens a new window, with its own explorer and tabs, connected to what the first one is;
  - drag a tab out of the tab bar and it opens in a new window where you drop it, or drag it onto another window's
    tab bar; the tab's menu and the palette also move it ("Mover a una ventana nueva", "Mover a la ventana 2");
  - a moved console keeps its session: same connection, open transaction, rows still to fetch and `#temp` tables;
  - the library, the AI assistant, the execution plan, the E-R diagram and the comparisons can go to a window of their
    own and come back ("Acoplar"); the library and the assistant work with the last window you used;
  - connections, library, settings, theme, shortcuts and Gib are the same in every window, and Gib lives in one of
    them at a time;
  - closing a window that is not the last asks what to do with tabs that would lose work (move them to the main
    window or discard them); "Salir de Celer" closes them all and the next start opens every window again, with its
    tabs, size, place and monitor (on another monitor if that one is gone).
- **Script library**, now useful beyond saving (Alt+8, or the book in the side bar):
  - folders and subfolders, tags and an optional connection per script; drag scripts and folders to move them;
  - search by name, folder, tag (`#tag`) and SQL; library scripts also appear in the palette;
  - open, or open and run (Ctrl+Enter), insert into the console, or drag into the editor to paste the SQL;
  - rename in place (F2), duplicate (Ctrl+D), copy the SQL, delete with undo (Del), context menu (Shift+F10);
  - a console opened from the library shows unsaved changes (dot in the toolbar and in the list); save them or drop them;
  - import `.sql` files, export a script as plain SQL, or a folder or the whole library as one `.sql` that imports back with its folders and tags;
  - sort by name or recent use, and show only the scripts of the active connection;
  - palette entries for all of the above.
- **Gib's advice about the statement you just ran**: `= NULL`, `NOT IN (SELECT …)`, comma joins without `WHERE`, and, when it was slow, `LIKE '%…'`, functions on columns in `WHERE`, `UNION` vs `UNION ALL` and `ORDER BY` without a limit. A query run again and again gets a nudge to save it in the library.
- **Connections reconnect on their own** (every engine): a session idle for more than a minute is checked with a cheap round trip before use, and every open session is checked when the computer wakes up or the network comes back.
  - With nothing to lose, the statement goes on in the new connection and the output says so; a statement that writes is never repeated (it is not known whether it ran), and neither is a read the server ended while it ran (an administrator's `KILL` or `pg_terminate_backend`, a server restart): Celer reconnects and says the statement was not run again.
  - **Never in silence with a transaction, #temp tables or `SET` of the session**: the statement does not run and the console says what was lost; a pending COMMIT fails instead of pretending it saved.
  - Transient failures when connecting (network coming back, a server starting, Azure's transient errors) are retried with a wait.
  - TCP keepalive on SQL Server, PostgreSQL and MySQL connections, so firewalls and NAT do not drop them while idle.
- **Connection state** on the explorer's connection dot and on each tab (connecting, reconnected, session lost, no connection), with the connect time in the tooltip.
- **Faster connections on every engine**:
  - a console connects in the background as soon as it opens or is shown, and its connection too when it needs no password;
  - each session starts straight in its database and transaction mode (no `USE` or extra round trips; on PostgreSQL, no second connection);
  - the connection of a closed session without state of its own is kept for a few minutes and reused by the next session with the same settings (PostgreSQL, MySQL, Informix, ODBC; SQL Server already did), and closed on disconnect;
  - fewer round trips on connect: PostgreSQL reads its database and version at once, MySQL and Informix remember the current database, the database list comes from the explorer's first level and autocompletion loads after the tree;
  - the time spent connecting shows in the output of the first statement of a console that had to connect.
- **"Probar conexión" step by step**: resolving the name, opening the port, TLS (negotiated on PostgreSQL, read from MySQL's greeting), logging in and a test query in the database, each one timed, the driver or route used and, on failure, what it means and what to do next to the driver's original error.
- **Connection form, paste a JDBC URL**: the engine and every field are filled from `jdbc:sqlserver`, `jdbc:jtds:sqlserver`, `jdbc:informix-sqli`, `jdbc:ids`, `jdbc:postgresql`, `jdbc:mysql`, `jdbc:mariadb` and `jdbc:sqlite` URLs; the URL's password is never copied, and unused properties are listed.
- **Connection form, field by field**: clear messages under each field (server, port, file, ODBC string, Informix database and INFORMIXSERVER, user, extra parameters, repeated name), with one-click fixes; errors block saving and testing. Fields an engine or option does not use are hidden, and the Informix protocol moves out of the advanced options.
- **Explorer folders**: nested folders ("Clientes/Egarsat") that can be created empty, renamed, dragged into each other and deleted (their contents move up), with undo; manual or alphabetical order.
- **Connection management in the explorer**: rename in place (F2), duplicate with the saved password (Ctrl+D), delete with undo (Delete), favourites on top (Ctrl+Shift+F) and recent connections; full context menus and keyboard shortcuts.
- **Search and quick filters** for connections by name, host, database, user, folder or engine, plus favourites, connected, production and per-engine filters (Ctrl+F).
- **Export and import connections** as a portable JSON without passwords; importing skips the connections that already exist.
- **Informix over JDBC (SQLI)**: Celer connects like DBeaver does, with IBM's JDBC driver, to servers that only listen on SQLI (`onsoctcp`, port 9088) and without the Client SDK.
  - The connection form has a new protocol, **Automático** (the default for new connections): the Client SDK when its ODBC driver is installed, JDBC otherwise. Saved connections keep their protocol.
  - Java 11 or newer is found on its own (Settings, `JAVA_HOME`, DBeaver's JRE, the `PATH`), and so is the JDBC driver (DBeaver's cache). What is missing can be downloaded, only when you ask, into Celer's data folder: Eclipse Temurin JRE 21 and the driver from Maven Central (15.0.1.4, which also reads Informix 15 servers), each checked against its SHA-256, with progress and cancel. No administrator rights are needed.
  - One Java process serves every JDBC connection; it starts while the password is asked. Results come in compact binary batches, with transactions, paging and database switching, and the same explorer, DDL, editing and scripts as the other Informix protocols.
  - Reads come in 256 KB blocks (`FET_BUF_SIZE=262144`, the fastest measured; "Parámetros extra" can change it): 200,000 rows in about 1 s, nearly three times faster than over DRDA.
  - Cancel stops the query on the server; when the server does not obey within 5 s (a proxy or firewall dropped the cancel), Celer cuts that connection and opens another one, says so if an open transaction was lost, and the other tabs are not affected.
  - "Probar conexión" says which way it connected.
- **Settings › Drivers** shows what each Informix protocol has (IBM CLI, Java and the JDBC driver, the Client SDK), with download buttons, "Usar" for DBeaver's copies and a check that starts Java.
- **Guide for Informix connections** in the app, shown instead of the raw error when a driver is missing or the server name, port or locale are wrong (`IM002`, `CLI0199E`, `SQL30081N`, -908, -761, -25596, -23101, -23197).
- **Azure Synapse dedicated SQL pool / PDW**, recognised on connect (`SERVERPROPERTY('EngineEdition')`) and named in the server description:
  - table DDL with its distribution (`HASH`, `ROUND_ROBIN`, `REPLICATE`) and storage (`CLUSTERED COLUMNSTORE INDEX` with its `ORDER`, `HEAP`, `CLUSTERED INDEX`), primary and unique keys `NOT ENFORCED`, no foreign keys;
  - execution plan through `EXPLAIN`: the distributed steps, with a warning on big data movements;
  - server activity from `sys.dm_pdw_exec_sessions` and `sys.dm_pdw_exec_requests`; "Terminar sesión" runs `KILL 'SID…'`;
  - the explorer leaves out what Synapse lacks (foreign keys, triggers, synonyms, sequences), and syntax Synapse rejects says so instead of showing the parser's raw error.
- **Fabric Warehouse / Synapse serverless**: table DDL with `IDENTITY` without seed and keys `NOT ENFORCED`.
- **SQL Server, faster connections**:
  - a console connects as soon as it opens, in the background, so the first run does not pay the login;
  - the connection of a closed session (a table, a count, a side session) is kept for a few minutes and reused by the next session with the same settings, without a new login; never one with a transaction, `#temp` tables or `SET` options of its own;
  - the database, the edition and the server description are read in a single round trip on connect, and are not asked again;
  - TDS packets of 8000 bytes (4096 before), as mssql-jdbc;
  - the output shows the time spent connecting or cutting the previous result when there was any; with `CELER_MSSQL_TRACE` set, every statement's times also go to the standard error.

### Changed
- **Releases are built entirely on GitHub Actions**, for Windows too: pushing a `vX.Y.Z` tag builds the three systems and publishes the release. `dev\release.ps1` only bumps the version, tags and pushes.
- **One file per kind, always with the same name**, so `releases/latest/download/<file>` and the README's Windows, macOS and Linux buttons always give the latest version: `Celer-Setup-Windows.exe`, `Celer-Portable-Windows.exe`, `Celer-macOS.dmg`, `Celer-Linux.deb`, `Celer-Linux.rpm`, `Celer-Portable-Linux.AppImage` and a single `SHA256SUMS.txt`. The version is in the release title, its tag and its notes.
- The Tauri NSIS installer and the MSI package are no longer published. Celer Setup covers both (also silently, for deployments); copies installed with them keep working.
- **Updates only when you ask**: Celer still checks for new versions, but downloads and runs nothing until you press *Actualizar*. The installer is downloaded to Celer's local data folder (`%LOCALAPPDATA%\es.celer.app\updates`, no longer the temp folder), it must match the release's `SHA256SUMS.txt`, it is checked again right before it runs, and it runs directly, without a command interpreter. The portable copy no longer opens Celer Setup: it opens the release page, like macOS and Linux. A downloaded update installs on close only if you chose *Al cerrar Celer*.
- **DBeaver passwords only on request**: *Importar conexiones* has the option *Importar también las contraseñas guardadas*, off by default. Only with it ticked, and when you press *Importar*, Celer reads DBeaver's encrypted `credentials-config.json`; listing the connections never opens it.
- **Uninstalling no longer starts a hidden `cmd`** to delete `uninstall.exe` after it closes. The running `uninstall.exe` stays in its folder (Windows does not let a program delete itself), the last screen says so, and the next installation removes it.
- The Windows executables carry a complete version resource (company, description, product, copyright).
- `workspace.json` moves to version 2 (one entry per window); the main window's tabs stay where older versions read
  them. Settings are saved as the keys that changed, merged by the core, so two windows never undo each other.
- Drag and drop inside Celer no longer goes through the native file drop handler.
- The library file moves to version 2 (folders and tags); version 1 files are read as they are, nothing is lost, and older Celer versions can still read the new file.
- Gib remembers the tips you have seen and shows the others first; warnings come once per session and tips at most twice. "Gib: volver a contar los consejos desde el principio" resets that.
- A tip Gib volunteers closes when you type, stays while the pointer is over it, and offers "No más consejos".
- Progress bars and the busy overlay animate with transforms only, and Gib's endless loops pause while the window is in the background.

### Fixed
- **Upgrading Celer with the installer dropped the desktop shortcut and the `.sql` association**: running a newer Celer Setup over an installation (`--silent`, or "Instalar" in the window) went back to the default options. It now keeps the current installation's shortcuts and `.sql` association; new `--no-desktop`, `--start-menu` and `--no-associate-sql` flags change them in silent mode.
- **Exporting a console result ran the script again**: after running a script (Ctrl+Shift+Enter), exporting a result re-ran every statement, writes included and without the production confirmation, and exported the first result instead of the one on show. Export now reads only the SELECT behind the result on show, and refuses a statement that writes.
- **Unsaved consoles closed without asking**: closing a console with changes not saved to its library script or its `.sql` file (Ctrl+W, the tab's ×) dropped them, and closing a window treated any console opened from a file as saved. Both now ask first.
- **JSON lost columns that share a name**: "Copiar como JSON" and the JSON export kept only one of a join's two `id` columns. Repeated names now get `_2`, `_3`… so every column is there.
- **JSON export sorted the keys alphabetically** instead of keeping the result's column order. Each object now has its keys in column order.
- **Shortcuts stopped working after the palette or a dialog**: closing the palette (Esc) or a confirmation left the focus nowhere, so Ctrl+Enter in the editor or the arrow keys in the grid did nothing until you clicked. The focus now goes back to where it was.
- **Ctrl+Shift+N in console results** did nothing: read-only grids took the key (NULL) without using it. It now opens a new window there, and sets NULL only in grids you can edit.
- **Ctrl+F5 in the explorer** did nothing, although the menu shows it for "Actualizar". It now refreshes the selected connection or folder.
- **Toasts covered the table changes bar**: a message at the bottom right hid Revertir and "Revisar y guardar" while it showed. With pending changes the messages now sit above the bar.
- **MySQL / MariaDB: a failed save was reported as saved**: when a later statement of a table save failed (a NULL in a `NOT NULL` column), the statements before it were committed and the toast said "Cambios guardados". A statement that fails now fails the whole script, so the save is rolled back and the error is shown, as on PostgreSQL.
- **Read-only connections**: a `DO` block, `EXPLAIN ANALYZE` of an `INSERT`/`UPDATE`/`DELETE` (MariaDB: `ANALYZE DELETE …`), and statements that turn the server's read-only mode off (`SET default_transaction_read_only = off`, `BEGIN READ WRITE`, `RESET ALL`, `set_config(…)`) were let through. They are now refused with "La conexión es de solo lectura".
- **Scripts lost statements in silence** (PostgreSQL, MySQL / MariaDB, SQLite, Informix, SQL Server): in `SELECT * FROM big_table; UPDATE …`, the statements after a result bigger than one page run only when that result is read to the end, and running something else first dropped them without a word. The console now says how many statements are waiting, and says so again if they were dropped. On SQL Server, where the rest of the batch is cancelled with the result when the session has nothing of its own to keep, the console says that too.
- **SQLite: manual mode went back to autocommit after the first Confirmar or Deshacer**, while the console still showed "Manual", so the next statements were saved at once and a later Deshacer undid nothing. Manual mode now opens a transaction with each statement that runs outside one, also after a `COMMIT` or `ROLLBACK` typed in the console.
- **Tables with a binary primary key** (`BINARY(16)` UUIDs, `bytea`, `BLOB`): edits and deletes in the table viewer matched no row, since the key was compared as the text `0x…`, and still said "Cambios guardados". The key is now written as a binary literal of the engine, and a save whose `UPDATE` or `DELETE` finds no row is undone with an error.
- **Export as SQL INSERT did not give back the same data**: on MySQL / MariaDB a `\` in text was read as an escape (`C:\dir\new` came back with a line break), binary columns were written as the text `'0x…'`, and PostgreSQL `NaN` / `Infinity` were written bare, which does not run. Backslashes are now doubled for MySQL, binary values are written as the engine's binary literal, and `NaN` / `Infinity` are quoted.
- **Exports cut binary values at 4 KB** (`bytea`, `BLOB`, `varbinary`), in every format and without a word. Exports now write the whole value; the grid still shows a preview.
- **Detener did not stop an export**: on a big export the cancel only reached a statement still running, so the export usually went on to the end while Celer said "Exportación cancelada". The export now stops at the next page, and Celer says it was cancelled only when it was (an export already finishing reports its rows).
- **A failed or cancelled export emptied the file it replaced**: exporting over an existing `informe.csv` truncated it at once, so an error or Detener halfway left a half file in its place. The export is now written to `informe.csv.partial` and moved over the file only when it is complete; otherwise the old file stays as it was and the partial one is removed.
- **Excel export of a big result used a lot of memory** (the whole workbook was kept in RAM) and said that Excel takes at most 1,048,575 rows only after reading every row. Rows now go to disk as they are written, and the limit is reported as soon as it is reached.
- **MySQL / MariaDB, SQLite: a result cut short after DDL**: in `CREATE TABLE x(a int); SELECT * FROM big_table`, refreshing the autocompletion closed the open result, and scrolling down then showed the rows read so far as the whole result. The autocompletion now waits until the result is read, and reading more rows from a result that was closed says so instead of ending it in silence.
- **SQLite in memory ("Memoria")**: the explorer, each console and each table tab had a database of their own, so a table created in a console was not in the explorer or in another console. All the sessions of the connection now share one in-memory database, which lasts until you disconnect.
- **SQLite**: a `CREATE INDEX`, `BEGIN` or other statement that changes no rows repeated the count of the `INSERT` before it ("3 filas afectadas"). It now says "CREATE ejecutado", as on PostgreSQL.
- **Read-only connections**: Export ran the statement under the cursor without the read-only check, so `DELETE … RETURNING` or an `INSERT … SELECT` went through. Export now refuses it like the console, and on PostgreSQL the server also enforces it (`default_transaction_read_only`).
- **Running a statement got slow after a while** with long queries in the history: once the history file passed 8 MB, it was read and rewritten on every statement. It is now cut down to about half by size, a single statement keeps at most 100,000 characters in the history, and the history is read and written off the window's thread.
- **Opening Celer twice lost changes**: a second Celer (the shortcut clicked again) kept its own copy of the connections and the workspace and wrote it over the first one's changes. Opening Celer while it runs now brings the window you used last to the front.
- **Saved connections could be wiped**: when `connections.json` could not be read at start (locked by an antivirus or a backup, damaged, or with one entry of an engine this version does not know), the explorer was empty and the next change saved that empty list over it. A locked file is now retried and never written over, a damaged one is set aside as `connections.json.unreadable-…`, entries that are not understood are kept in the file, and Celer says what happened.
- **Partial commit after a failed reconnect**: if the connection dropped with a transaction open while the server could not be reached (the explorer refreshing, the PC waking up), the transaction was forgotten, and once the network was back the next statements and the COMMIT ran on a new connection. The next statement now fails with "se han perdido la transacción abierta", and a COMMIT says its changes were not saved.
- **SQL Server named instances**: the form kept the pre-filled port 1433 when an instance was given (typed, split from `servidor\instancia` or pasted in a JDBC URL), so Celer went to 1433 instead of asking SQL Server Browser for the instance's port. With an instance and the default port, the port is now left empty; a port you type stays, and 1433 typed back next to an instance gets a warning with a «Vaciar» fix.
- "Probar conexión" marked "Inicio de sesión" failed when only the database was wrong (PostgreSQL, MySQL, SQL Server): the login is now shown as correct and "Base de datos" as the step that failed.
- **SQL Server**: a JDBC URL with a bracketed IPv6 address (`jdbc:sqlserver://[2001:db8::5]:1500;…`) silently became `localhost:1433`. The address and port are now read, and a server part Celer cannot read says the URL was not understood.
- **Informix over DRDA**: a session ended by the server (`onmode -z`, a restart, the network) was reopened by IBM's CLI driver itself, in silence, so Celer could not say what was lost with it. Celer now turns that off (`enableACR` false in a `db2dsdriver.cfg` of its own, unless you have one) and reconnects and warns as on the other engines.
- **Gib no longer gave tips**: since he learnt to swat the cursor, a click only made him grumpy, and his first proactive tip waited 15 minutes. A click gives a tip again (four clicks in a row is pestering), and the first tip comes a few minutes into the session.
- Gib swatted at the cursor while showing a tip, and his "column does not exist" hint pointed at table names.
- "Animaciones: reducidas" in Celer's settings was ignored by the start-up animation and by Gib's blinking when the system did not ask for reduced motion.
- **MySQL / MariaDB**: a connection that dropped was reopened in silence on the next statement, losing an open transaction, temporary tables and session variables without a word.
- **SQL Server**: a connection that dropped with a transaction open was replaced on the next statement and the loss only showed in the timing line.
- "Probar conexión" on a saved connection with the password left as it was ("sin cambios") tried an empty password instead of the saved one.
- **Informix**: importing a DBeaver or DbVisualizer connection keeps its `informixserver` and the other URL properties ("Parámetros extra"), and uses "Automático" instead of DRDA.
- **Informix**: an empty database no longer sends `DATABASE=;` to the driver; DRDA asks for the database before connecting.
- Driver downloads use the system's proxy (Windows Internet settings or `HTTPS_PROXY`) and can be cancelled.
- **SQL Server**: running a statement after a big result left half read (the first page of 500) no longer waits up to 3 s for the rest of it and then reconnects, losing the session:
  - a session with nothing of its own goes on at once in its reserve connection, opened in the background while the result was open (same database, startup script applied); the old one is cut with the TDS `ATTENTION` signal and closed in the background;
  - a session with an open transaction, the manual transaction mode, `#temp` tables or `SET` options of its own keeps its connection: the rest is read, with its progress next to the running time, and "Detener" is the only way to cut it (then the session is lost).
- **SQL Server: a SELECT after an UPDATE without `;` showed no grid**: in `UPDATE t SET … ` + new line + `SELECT * FROM t`, the batch went as a single DML statement, so the SELECT's rows were dropped and added to the affected count. Only a batch of one statement is run that way now.
- **Informix schema sync dropped column defaults**: the `ALTER TABLE … MODIFY` written for a column whose type or `NULL` changed left out the column's `DEFAULT`, and Informix drops what `MODIFY` does not repeat. The `DEFAULT` is now kept, and a comment warns that the column's own constraints (`UNIQUE`, `REFERENCES`, `CHECK`, a one-column `PRIMARY KEY`) must be added again.
- **SQL Server: `EXECUTE AS` could be lost or leak to another console**: after `EXECUTE AS`, `SETUSER`, `OPEN SYMMETRIC KEY` / `OPEN MASTER KEY` or a global cursor, leaving a big result half read moved the session to another connection without them, and closing the console left that connection, still as the other user, for the next session. They now count as session state: the session keeps its connection and it is never reused by another one.
- **SQL Server: the DDL of a table left things out**: `IDENTITY` was always written `(1,1)`, `CHECK` constraints, `INCLUDE` columns, index filters (`WHERE …`) and `PERSISTED` were missing, and columnstore, XML and spatial indexes came out as plain indexes, so the DDL (and schema compare for a missing table) built a different table. They are now written as the server has them.
- **Informix: the DDL of a table had no foreign or unique keys**, and wrote the primary key's columns in table order (`PRIMARY KEY (a, b)` for a key on `(b, a)`). `UNIQUE (…)` and `FOREIGN KEY (…) REFERENCES … [ON DELETE CASCADE]` are now written, and every key in its own column order.
- **Informix: a script with a routine went as one statement**: when `CREATE PROCEDURE`, `CREATE FUNCTION` or `CREATE TRIGGER` appeared anywhere in a script, even in a comment or a string, the whole script was sent at once and failed. Only the routine itself, from `CREATE PROCEDURE` to its `END PROCEDURE` (or `END FUNCTION`), is now kept whole; the rest is split on `;` as usual, so a `dbschema` output runs.
- **SQL Server: `money` and `smallmoney` lost their decimals**: `12.5` showed instead of `12.5000`, and large amounts could show a rounded last digit. They now show exact with 4 decimals, as in SSMS (up to ±450,359,962,737; beyond that the driver library has already rounded the last digit).
- **Generic ODBC: a 32-bit driver was reported as missing**: "Probar conexión" with a driver or DSN installed only in 32 bits (the Access, Excel or dBase drivers that come with Windows) said it did not exist. It now says that it is 32-bit only and Celer needs the 64-bit one, and the "architecture mismatch" error (IM014) gets the same advice.
- **Informix: `INTERVAL DAY(5) TO HOUR` showed as `INTERVAL DAY TO HOUR`** in the columns and the DDL, losing the leading field's precision. It is now written when it is not the default.
- **SQL Server: scripts with `GO` failed**: the `GO` lines of a script (as SSMS writes them with "Generar script") went to the server, which refused them, so a `CREATE VIEW` or `CREATE PROCEDURE` after another statement could not run. Each batch between `GO` lines is now sent in turn, `GO n` sends it n times, an error says "Lote 2 de 5" and stops the script, and batches waiting behind a result of more than one page are told, as on the other engines.
- **SQL Server**: a query whose server took more than 30 s to answer failed with a time-out from the driver; it now runs until it ends or is cancelled.
- **Azure Synapse dedicated SQL pool**:
  - generated `SELECT`s use `TOP` (Synapse has no `OFFSET … FETCH`);
  - `USE` and changing the database of a console or of the explorer reconnect to that database, since Synapse has no `USE`;
  - the explorer's row counts come from `sys.dm_pdw_nodes_db_partition_stats` (`sys.partitions` lacks them there), and without permission to read it the tables are listed without counts;
  - primary and unique keys `NOT ENFORCED` are also read from `sys.key_constraints`, for the DDL, the explorer and the key columns;
  - if the server refuses the manual transaction mode, the console says so and stays in automatic mode.
- **SQL Server**: the DDL of a table failed on Azure Synapse dedicated SQL pool ("Parse error … Incorrect syntax near 'FOR'", code 103010). Index and key columns are no longer joined with `FOR XML PATH`, which Synapse, PDW and Fabric lack; the explorer's "Índices" and "Claves foráneas" too. Same result on SQL Server.
- **A console could run on the connection it had before**: changing a console's connection while its session was still opening attached the old connection's session, so statements ran on the wrong server. The old session is now closed when it arrives and the console opens its own on the new connection.
- **"Volver a ejecutar" lost a selection made while it ran**: text selected in the editor during a re-run (or an assistant's "Ejecutar") was replaced by the old selection when it finished, so the next Ctrl+Enter ran the statement at the cursor instead. The selection is now left alone.
- **Changing a console's connection rolled back its transaction without asking**: picking another connection with a transaction open (or a statement running) closed the session silently. It now asks first, as closing the console does.
- **Autocompletion could describe the previous database**: choosing a big database and then right away a small one could leave the console's completion, warnings and assistant context on the big one. An answer for a database no longer on show is now dropped.
- **The status bar kept the previous tab's figures**: the selection's sum, average and counts, and the editor's Ln/Col, stayed from the tab you left. They now describe the active tab.
- **The assistant's or library's window lost a console's tables** after you went to another window and back: the window you came back to did not send its completion again. It now sends everything again when it gets the focus back.
- **Slow editor on very long scripts**: moving the cursor or typing in a multi-megabyte `.sql` re-split the whole script each time to shade the current statement. Scripts over 200 KB no longer get the shading (as with the missing-`WHERE` warning), and shorter ones split only when the text changes.
- **AI assistants (MCP) could call blocked functions by quoting their name**: `"pg_read_file"(…)`, `"pg_terminate_backend"(…)`, `` `get_lock`(…) `` or `[xp_cmdshell]` got past the list of forbidden functions, even on read-level and production connections. Quoted, bracketed and schema-qualified names are now checked like plain ones, and PostgreSQL `U&"…"` identifiers are refused.
- **Read-only connections, SQL Server**: a bare procedure call at the start of a batch (`sp_executesql N'DELETE …'`, also after a `GO`), a write after another statement without `;` (`DECLARE … IF … DELETE …`) and pass-through queries (`OPENQUERY`) were let through. A batch or statement must now start with a reading word (`SELECT`, `WITH`, `SET`, `DECLARE`, …) and contain no write. PostgreSQL `REFRESH MATERIALIZED VIEW` and `CLUSTER` are refused too.
- **Production connections did not always confirm**: on MySQL / MariaDB a `#` comment line before `DROP`, `DELETE` or `UPDATE` hid it from the "confirm dangerous changes" dialog, and `EXPLAIN ANALYZE DELETE …` (PostgreSQL; MariaDB `ANALYZE DELETE …`), which runs the DELETE, never asked. Both now ask, and the missing-`WHERE` warning sees them too.
- **A password typed into the ODBC connection string was saved in clear**: `PWD=` in the string (as its example suggested) or `password=` in "Parámetros extra" went into `connections.json` and into "Exportar conexión (sin contraseña)". It is now moved to the credential store on save (and at start for connections saved before), the export leaves it out, the form warns and offers "Mover a «Contraseña»", and the password field no longer hides when the string has one.
- **AI assistants (MCP) could read protected columns** (`password_hash` and the like, shown as `[oculto]`) through a whole row (`SELECT t FROM users t`, `row_to_json(t)`), a column alias list (`WITH s(a, b) AS (SELECT * FROM users) …`), a `UNION` under another query's column names, or on MySQL / SQL Server a column of another database. These queries are now refused on tables with protected columns, and other databases' protected columns count. The documentation now says that masking works on names and is best-effort.
- **The AI assistants' log could hide the query that ran**: it kept the first 500 characters of the SQL, so a long leading comment left the real query out. The log now keeps the SQL without its comments, and a long one keeps its first and last 2,000 characters.
- **Moving a tab with a big loaded result to another window was slow**: the result was copied twice through the app's internal store before being sent. It is now sent as it is, and a tab with more than 100,000 loaded rows says the move may take a few seconds.
- **Faint syntax and object colours in "Alto contraste claro" and Sand**: type names, parameters, punctuation and the explorer/E-R object icons kept the dark theme's pale colours, about 2:1 on white. Both themes now have their own dark values (4.5:1 or better in Alto contraste claro, 3:1 or better for Sand's icons).
- **Hard-to-read "Ejecutar" button**: its white label on the green button was 1.5:1 in "Alto contraste oscuro" and below 4.5:1 in every theme but "Alto contraste claro". The dark themes now use a black label, and Celer Claro and Sand a slightly darker green.
- **Japanese, Chinese or emoji text spilled into the next columns** of a result: cells were cut by character count, as if every character were as wide as a Latin one. Text with such characters is now measured and ends in "…" inside its own column, and the column's automatic width uses the measured width.
- **White labels on the accent and on red buttons were hard to read**: "Guardar y conectar", "Empezar" and the other main buttons were white on the default accent (3.1:1), and "Eliminar"-style buttons and the PROD tag white on red, also in both high-contrast themes. The label is now black or white, whichever reaches 4.5:1 on the chosen accent, and each theme's red has its own label colour.
- **The editor's find/replace panel was in English** ("Find", "next", "match case"…), as were its folding and go-to-line texts. They are now in Spanish.
- **Pale secondary text in Sand**: the top bar's "Nuevo", the settings navigation, the status bar and the explorer counts were at 3.7:1 and 2.3:1. Sand's secondary and faint text are now darker, 4.5:1 or better.
- **Faint text that carries information was hard to read** in Celer Claro, Celer Oscuro, Darcula and Fjord: explorer row counts, headings such as "EMPEZAR" and the hints under fields were at 2.6–3.9:1. The faint text colour now reaches 4.5:1 on the panels and surfaces in every theme.
- **The start guide's appearance step left out the high-contrast themes** its welcome card mentions. "Alto contraste oscuro" and "Alto contraste claro" are now offered there too.
- **A console with no connection was titled "console"**, in English. It is now "consola", and still takes the connection's name when you pick one.
- **The table viewer hid its ORDER BY field in narrow panes** (under 760 px, e.g. a 1024-wide window with the explorer open), so an active ordering was out of sight. The field now stays, wrapping with the rest of the toolbar.
- **The "Ventana nueva" action had a long, cut-off name** that included notes about Ctrl+Mayús+N elsewhere. It is now just "Ventana nueva", with the note as a tooltip in the action search and the shortcut settings.

## [2.0.1] - 2026-10-08

### Fixed
- **SQL Server**: closing a result before reading it all could crash the session ("no reactor running").
- **SQL Server**: text values are written as `N'…'`, so accents and other Unicode characters survive filters, edits and scripts.
- **Informix** (IBM driver on macOS and Linux): database and object names came back cut or with garbage; the driver's 32-bit lengths are now read as such.
- **Informix**:
  - foreign keys appear in the explorer ("Claves foráneas"), with their columns and the table they point to;
  - DATETIME values are written with exactly their column's fields (YEAR TO MINUTE, FRACTION(3)…), so a value from the grid can be edited, filtered and compared;
  - fractions of seconds are shown with the column's digits;
  - BOOLEAN filters and edits use `'t'` / `'f'`;
  - a script with several statements now runs all of them, not just the first: table edits, data comparison and schema comparison scripts were partly lost;
  - generated scripts no longer quote names, which Informix took as text.
- Integration tests against real SQL Server 2022 and Informix servers cover filters, edits, dates and times, MERGE, foreign-key lookup, cancel, data comparison and the startup script; execution plans and schema comparison on SQL Server.

## [2.0.0] - 2026-10-08

### Added
- **Execution plans as a tree** for every engine (Ctrl+Mayús+E, and "Analizar" to run and measure):
  - PostgreSQL and MariaDB with real rows and times;
  - MySQL, SQLite and SQL Server;
  - warnings worth acting on: big full scans, estimates far from reality, sorts spilling to disk, missing indexes suggested by SQL Server.
- **Entity-relationship diagram** of a schema:
  - tables laid out by dependency, crow's-foot relations, search;
  - hover to light a table's relations, double-click to open it;
  - export to SVG.
- **Schema comparison**: mark a schema in the explorer, then "Comparar con…" on another one (same or another connection).
  - Lists the tables that exist on only one side, and columns with another type or nullability.
  - Writes a script that makes the target match the source, in a console of the target, to review before running it.
  - Anything that would delete data stays commented out.
- **Data comparison** of two tables: mark one, then "Comparar datos con…" on the other.
  - Rows are matched by the primary key; changed cells, rows only in one table and new rows are marked (hover a changed cell for its previous value).
  - A script makes the target's rows match: INSERT and UPDATE, with the DELETEs commented out.
- **Server activity**: sessions and running queries, with cancel and kill (PostgreSQL, MySQL/MariaDB, SQL Server, Informix).
- **Compare results**: pin a result, run again and compare. Changed cells, new rows and rows that are gone are marked, matched by a key that is guessed or chosen.
- **Pinned results** that survive new runs, and a **quick filter** over the loaded rows.
- **Script library** (Biblioteca): named scripts saved in the app (Ctrl+Alt+B), to open, rename, update and delete from the side panel.
- **Configurable keyboard shortcuts** (Ajustes › Atajos de teclado):
  - record new keys, remove keys, reset one command or all;
  - conflicts offer to move the key;
  - the editor's own keys are flagged;
  - AltGr characters (€, @, #) are never taken as shortcuts.
- **Live templates** (sel, selw, ins, upd, cte, …) with linked fields, editable in Ajustes › Plantillas.
- **Query parameters** (`:name`, `?`, `${name}`) asked before running.
- **Typed cell editors** in the table viewer:
  - booleans with t / f / space or a true–false picker;
  - dates with a calendar that keeps the time and the zone;
  - foreign keys with the referenced rows to pick from, searched by key or by a name-like column.
- **Import JSON and Excel / OpenDocument** (.xlsx, .xls, .ods, with a sheet chooser), next to CSV.
- **More generated scripts**: SELECT with JOINs of the foreign keys, UPSERT / MERGE, DROP, COUNT, `:name` parameters.
- **Startup script per connection** (SET search_path, SET LOCK MODE…). It runs on every connection the driver opens, reconnects included.
- Export and copy as **XML**; the value viewer indents XML as well as JSON.
- Scripts keep their **encoding** (UTF-8, UTF-8 with BOM, UTF-16, Windows-1252) and **line endings** when saved in place (Ctrl+S, "Guardar como…" Ctrl+Mayús+S).
- Undo a pending table edit per cell or per row.
- Table tabs, console cursors, autocommit mode and files are restored with the workspace.
- **Gib** has a life of his own when you are idle:
  - yawns, goes for a coffee, codes on his laptop, dozes, juggles, reads, dances…
  - swats the cursor like a fly if you poke him while he waits;
  - follows the system's reduced-motion setting, or Ajustes › Animaciones.

### Fixed
- **Desconectar** did nothing: the session stayed in the store. It now closes every session of the connection, cancels running exports and asks first when there is an open transaction or unsaved edits.
- The start-up guide was lost when its "import from DBeaver" step opened the import assistant.
- "Actualizar" in the explorer did not reload folders already expanded below the node: a table created elsewhere did not show up.
- A DELETE or UPDATE inside a CTE (`WITH d AS (DELETE …) SELECT …`) is now warned about and confirmed in production.
- Big integers in JSON imports are kept exactly (no rounding past 2^53).
- A settings, workspace or library file that cannot be read is set aside instead of being overwritten.
- The console toolbar no longer paints over the side panel in narrow windows; side panel tabs show icons only when narrow.
- Many smaller fixes from three review passes (explain cursors and transactions, SQL Server DML plans, MySQL subqueries in plans, PostgreSQL parallel times, Informix database switching…).

## [1.3.1] - 2026-10-08

### Added
- Drag connections between folders in the explorer (drop on a folder, on another connection to place it
  before it, or on "Sin carpeta" to take it out of its folder).

### Fixed
- The folder selector in a connection's properties only listed the current folder. It now lists every folder,
  "Sin carpeta" and "Nueva carpeta…".
- The guided tour's highlight ring was cut off at the window edges; it is now drawn inside the element.

### Changed
- New README (English and Spanish) with a screenshot gallery, and a social preview image for the repository.

## [1.3.0] - 2026-10-08

### Added
- **Import connections from DBeaver and DbVisualizer** ("Nuevo" menu, command palette or the start-up guide).
  - Shows a checklist of what was found and maps each driver to Celer's.
  - Flags connections that already exist and lists unsupported drivers explicitly.
  - Keeps folders, production flags and SQL Server instances.
  - Optionally imports DBeaver's saved passwords into the OS credential store.
  - Never modifies the source tools.
- **Ctrl+click / F4 / Ctrl+B on a table name** (or an alias) in the SQL opens the table. Holding Ctrl underlines it like a link.
- **Foreign keys you can follow**:
  - Ctrl+click on an FK value (or "Ir a la fila referenciada") opens the referenced row;
  - FK columns are marked with ↗ in the header;
  - the "Claves" tab opens the referenced table.
- Gib is sad while being uninstalled (and a tear falls).

### Fixed
- Completion offered only keywords and functions before a console's first run, and never unqualified
  columns. It now uses the real catalog from the moment the connection opens, with context:
  - tables after FROM/JOIN/UPDATE/INTO;
  - the statement's columns (with their table or alias) everywhere else;
  - alias./table. → columns, schema. → tables.
- Gib lost his shirt, sleeves and fur when another Gib was hidden in an inactive tab (shared SVG ids).
  His left arm is now drawn in front of the torso.
- Gib at the laptop (busy) was redrawn:
  - real arms and a big laptop;
  - a focused face instead of a cross one;
  - typing animation with a glint on the glasses.
- The start-up tour's bubble could be cut at the window edges, and the last step cropped Gib.
  The bubble now uses its real height and always fits; the spotlight covers Gib entirely.
- "1 filas" → "1 fila".

### Changed
- Dependencies: ureq 3 (update checks and driver downloads), sha2 0.11, mysql 26.
- macOS and Linux packages are built on demand (manual workflow) instead of on every release.

## [1.2.0] - 2026-10-08

### Added
- Busy overlay with Gib over the grid for long operations. It shows live progress and has **Cancelar**:
  - "Cargar todo" stops after the chunk in flight and keeps the rows loaded so far;
  - server reloads with filters or sorting are cancelled on the server.
- WHERE box help in the table viewer:
  - warns while you type when `"text"` would be read as a column name (PostgreSQL, SQL Server, Informix), with a one-click fix to `'text'`;
  - suggests `'%text%'` for `LIKE` without wildcards;
  - points engine errors at the right spot of your WHERE instead of the generated query.

### Fixed
- The window froze with 100k+ rows loaded: select all, copy, column selection and search did quadratic work
  (`unwrap` walked every row on each call). With 200k rows, select all now takes ~40 ms and copying ~250 ms.
- Local sorting of big console results is several times faster (sort keys are computed once).
- Release notes in the update dialog: wrapped list items were shown as loose paragraphs.

## [1.1.0] - 2026-10-07

### Added
- Native **PostgreSQL** driver: server-side cursors for paging, cancellation, manual/auto transactions,
  multi-database tree, full DDL reconstruction, dollar-quote aware splitter, error positions.
- Native **MySQL / MariaDB** driver: streaming reader with bounded memory, `KILL QUERY` cancellation,
  `DELIMITER`-aware splitter, TLS modes, `SHOW CREATE` DDL.
- Redesigned interface (warm palette, dense and quiet layout) with 8 themes, virtualised explorer, command
  palette, inspector (value, record, history), Output log, toasts and context menus.
- Custom window frame with Windows 11-style caption buttons in the theme's colours.
- **Gib**: startup splash (thinks → idea → hops to the status bar), reactions to queries, errors, connections and
  commits, contextual tips learned from use.
- **Start-up guide**: appearance, first connection or a sample SQLite database, an interactive spotlight tour of the
  interface and the essential shortcuts.
- Table viewer: per-column filter chips (incl. value checklists), server-side sorting, exact row count.
- Export to CSV, TSV, Excel, JSON, SQL INSERT (batched), Markdown and HTML with progress, cancel and
  "show in folder"; import from CSV/TSV with column mapping in a single transaction.
- **AI**: in-app SQL assistant with Claude (schema only, never row data; key in the OS credential store) and an
  **MCP server** (`celer.exe --mcp`) with per-connection permission levels, row limits, sensitive-column masking
  and an audit log.
- Official engine logos (PostgreSQL, MySQL, MariaDB, SQLite) and a redesigned app logo and icon.
- **Celer Setup**: a custom installer and uninstaller in the app's style (per-user, no admin), with a silent mode.
- **Automatic updates**: Celer looks for new releases on start-up, shows what's new and updates itself in one click.
  - The download is verified against the release's SHA-256 sums.
  - The installer keeps your options and reopens Celer.
  - Closing Celer with an update downloaded installs it quietly.
- Gib has articulated arms and full-body animations: hand on chin while thinking, finger up on an idea, a real wave.
- End-to-end test harness over CDP (`dev/e2e.mjs`) and live database integration tests.

### Fixed
- Desktop sessions could not open (Tauri 2 expects camelCase command arguments).
- Ctrl+Enter right after `;` ran the next statement; the formatter swallowed code after `--` comments.
- Manual transaction mode was lost after a reconnect; read-only connections could be bypassed with a batch.
- Saving table edits is now atomic; LIKE filters escape `%`/`_`; MySQL backslashes and dialect quoting.
- F5 no longer reloads the window; closing asks about open transactions and unsaved edits.
- Load-all of 200k rows went from 23 s to 1.3 s with an eighth of the memory.

## [1.0.0] - 2026-09-30

### Added
- Phase 1 client: SQL Server, Informix, SQLite and ODBC drivers, CodeMirror editor, canvas grid, table viewer,
  export, history and themes.

[Unreleased]: https://github.com/e-omunoz/celer/compare/v2.10.0...HEAD
[2.10.0]: https://github.com/e-omunoz/celer/compare/v2.9.1...v2.10.0
[2.9.1]: https://github.com/e-omunoz/celer/compare/v2.9.0...v2.9.1
[2.9.0]: https://github.com/e-omunoz/celer/compare/v2.8.0...v2.9.0
[2.8.0]: https://github.com/e-omunoz/celer/compare/v2.7.0...v2.8.0
[2.7.0]: https://github.com/e-omunoz/celer/compare/v2.6.0...v2.7.0
[2.6.0]: https://github.com/e-omunoz/celer/compare/v2.5.0...v2.6.0
[2.5.0]: https://github.com/e-omunoz/celer/compare/v2.4.0...v2.5.0
[2.4.0]: https://github.com/e-omunoz/celer/compare/v2.3.0...v2.4.0
[2.3.0]: https://github.com/e-omunoz/celer/compare/v2.2.0...v2.3.0
[2.2.0]: https://github.com/e-omunoz/celer/compare/v2.1.1...v2.2.0
[2.1.1]: https://github.com/e-omunoz/celer/compare/v2.1.0...v2.1.1
[2.1.0]: https://github.com/e-omunoz/celer/compare/v2.0.1...v2.1.0
[2.0.1]: https://github.com/e-omunoz/celer/compare/v2.0.0...v2.0.1
[2.0.0]: https://github.com/e-omunoz/celer/compare/v1.3.1...v2.0.0
[1.3.1]: https://github.com/e-omunoz/celer/compare/v1.3.0...v1.3.1
[1.3.0]: https://github.com/e-omunoz/celer/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/e-omunoz/celer/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/e-omunoz/celer/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/e-omunoz/celer/releases/tag/v1.0.0
