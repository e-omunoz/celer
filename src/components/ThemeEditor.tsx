// Ajustes › Editor de tema (also from Apariencia): a custom theme from any built-in one, every token grouped and
// searchable (the SQL editor's syntax with bold/italic/underline, its chrome and metrics, the results grid…), fonts,
// radius, row height, shadows and animation speed, the theme's flair (loaders, rider, captions, Gib, app icon;
// src/flair.ts), undo/redo, reset per token and per group, values copied from another theme, contrast warnings
// inline and in a list, a live preview (ThemePreview.tsx), and the themes saved, duplicated, renamed, deleted,
// exported, imported and proposed to the project. The whole interface shows the theme being edited live
// (state.ts, themeDraft).

import { Copy, Download, Plus, Redo2, RotateCcw, Search, Send, Trash2, TriangleAlert, Undo2, Upload, X } from "lucide-solid";
import { createEffect, createMemo, createSignal, For, onCleanup, Show, untrack, type JSX } from "solid-js";
import { isTauri } from "../api";
import { contrastOf, parseColor, toHex, wcagLevel } from "../contrast";
import { applyTheme, confirmDialog, currentTheme, notify, setState, setThemeDraft, state } from "../state";
import {
  activeCustomTheme,
  choiceOf,
  customThemeById,
  deleteCustomTheme,
  endThemePreview,
  exportCustomTheme,
  importCustomTheme,
  saveCustomTheme,
  setThemeEditorTarget,
  setThemeLeaveGuard,
  themeEditorTarget,
} from "../themeStore";
import {
  BUILTIN_THEMES,
  CONTRAST_PAIRS,
  EDITOR_FONTS,
  EDITOR_METRICS,
  MOTION_SPEEDS,
  RADIUS_RANGE,
  ROW_RANGE,
  SHADOWS,
  STYLE_TOKENS,
  TEXT_STYLES,
  TOKEN_GROUPS,
  UI_FONTS,
  baseStyle,
  blankTheme,
  builtinFlair,
  duplicateTheme,
  exportThemeJson,
  themeAccent,
  isCommunityTheme,
  isSafeColor,
  newThemeId,
  sanitizeStyles,
  themeProposalProblems,
  themeSubmissionUrl,
  uniqueThemeName,
  type BuiltinTheme,
  type CustomTheme,
  type EditorMetrics,
  type ShadowLevel,
  type TextStyle,
  type TokenInfo,
} from "../themes";
import { GIB_ACCESSORIES, GIB_ACCESSORY_LABEL, type GibAccessory } from "../gib/prefs";
import { LOADER_STYLES, RIDERS, SPLASH_SETS, compactFlair, resolveFlair, type FlairOverrides, type LoaderStyle, type RiderId, type SplashSetId } from "../flair";
import { defaultSettings } from "../types";
import { ThemePreview } from "./ThemePreview";
const ALL_NAMES = TOKEN_GROUPS.flatMap((group) => group.tokens.map((token) => token.name));

/** What every token comes to now, as the browser computed it (rgb()/color()), read through a hidden probe. */
function readTokens(): Record<string, string> {
  const probe = document.createElement("span");
  probe.style.display = "none";
  document.body.appendChild(probe);
  const out: Record<string, string> = {};
  try {
    for (const name of ALL_NAMES) {
      probe.style.color = "";
      probe.style.color = `var(${name})`;
      out[name] = getComputedStyle(probe).color;
    }
  } finally {
    probe.remove();
  }
  return out;
}

/** A colour the browser understands (and the theme may hold: no url(), nothing that loads). */
function validColor(value: string): boolean {
  return isSafeColor(value) && (typeof CSS === "undefined" || CSS.supports("color", value));
}

/** A copy detached from the Solid store proxies (structuredClone cannot clone them). */
const plainClone = <T,>(v: T): T => JSON.parse(JSON.stringify(v));

const same = (a: CustomTheme | null, b: CustomTheme | null) => JSON.stringify(a) === JSON.stringify(b);

/** A theme with every field present (themes kept by older versions lack the newer ones). */
const complete = (theme: CustomTheme): CustomTheme => ({ ...theme, styles: theme.styles ?? {}, editor: theme.editor ?? {}, author: theme.author ?? "", description: theme.description ?? "" });

const TOKEN_LABEL = new Map(TOKEN_GROUPS.flatMap((group) => group.tokens.map((token) => [token.name, token.label] as const)));

/** Lower case without accents, for the token search. */
const fold = (text: string) => text.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();

async function openLink(url: string) {
  if (isTauri()) {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  } else window.open(url, "_blank", "noopener");
}

/** Undo steps kept by the editor. */
const HISTORY_MAX = 100;
/** Changes to the same thing closer than this (dragging a colour picker or a slider) are one undo step. */
const COALESCE_MS = 700;

/** Ajustes › Editor de tema (a section of its own in the General group; Apariencia opens it on a theme). */
export function ThemeEditor() {
  const target = untrack(themeEditorTarget);
  const names = (except = "") => state.settings.customThemes.filter((theme) => theme.id !== except).map((theme) => theme.name);
  const fresh = (base: BuiltinTheme): CustomTheme => ({
    ...blankTheme(newThemeId(), uniqueThemeName("Mi tema", names()), base),
    // The accent goes with the theme: exported, it looks the same on a machine with another accent.
    colors: { "--accent": themeAccent(base, state.settings.accent, defaultSettings.accent) },
  });
  // "new": a new theme from the one in use; an id: that theme; nothing: the custom theme in use, or a new one.
  // A community theme in use is read-only: the editor opens a copy of it as a new theme of the user's.
  const picked = target !== "new" ? (target && customThemeById(target)) || activeCustomTheme() : null;
  const first = complete(picked && isCommunityTheme(picked.id) ? duplicateTheme(picked, newThemeId(), names()) : picked || fresh(currentTheme().base));
  /** The theme as last saved (null: new, not saved yet). */
  const [saved, setSaved] = createSignal<CustomTheme | null>(customThemeById(first.id) ?? null);
  const [draft, setDraft] = createSignal<CustomTheme>(plainClone(first));
  /** What the draft was when it was opened, saved or reset: a new theme nobody has touched has nothing to lose. */
  const [pristine, setPristine] = createSignal<CustomTheme>(plainClone(first));
  const [group, setGroup] = createSignal("general");
  const [values, setValues] = createSignal<Record<string, string>>({});
  const [bad, setBad] = createSignal<Record<string, string>>({});
  const [query, setQuery] = createSignal("");
  const [undoStack, setUndoStack] = createSignal<CustomTheme[]>([]);
  const [redoStack, setRedoStack] = createSignal<CustomTheme[]>([]);
  let lastKey = "";
  let lastAt = 0;
  const dirty = () => !same(pristine(), draft());
  /** Opens `theme` in the editor (`isSaved`: it is one of the saved themes, not a new draft). */
  const load = (theme: CustomTheme, isSaved: boolean) => {
    const full = complete(theme);
    setSaved(isSaved ? full : null);
    setDraft(plainClone(full));
    setPristine(plainClone(full));
    setUndoStack([]);
    setRedoStack([]);
    lastKey = "";
  };
  /** A new draft, one undo step (`key`: repeated changes of the same thing in a row are one step). */
  const commit = (next: CustomTheme, key = "") => {
    const now = Date.now();
    if (!key || key !== lastKey || now - lastAt > COALESCE_MS) setUndoStack([...undoStack().slice(-(HISTORY_MAX - 1)), plainClone(draft())]);
    lastKey = key;
    lastAt = now;
    setRedoStack([]);
    setDraft(next);
  };
  const undo = () => {
    const stack = undoStack();
    if (!stack.length) return;
    setRedoStack([...redoStack(), plainClone(draft())]);
    setUndoStack(stack.slice(0, -1));
    lastKey = "";
    setDraft(stack[stack.length - 1]);
  };
  const redo = () => {
    const stack = redoStack();
    if (!stack.length) return;
    setUndoStack([...undoStack(), plainClone(draft())]);
    setRedoStack(stack.slice(0, -1));
    lastKey = "";
    setDraft(stack[stack.length - 1]);
  };

  // Live: the whole interface shows the draft, and the colours it comes to are read back for the fields.
  createEffect(() => {
    const next = plainClone(draft());
    untrack(() => {
      setThemeDraft(next);
      applyTheme();
      setValues(readTokens());
    });
  });
  setThemeLeaveGuard(leaveChanges);
  onCleanup(() => {
    setThemeLeaveGuard(null);
    setThemeEditorTarget("");
    endThemePreview();
  });

  const update = (patch: Partial<CustomTheme>, key = "") => commit({ ...draft(), ...patch }, key);
  // Flair: what the draft overrides, and what its base theme brings (shown as the "from the base" choice).
  const ownFlair = (): FlairOverrides => draft().flair ?? {};
  const baseFlair = () => resolveFlair(builtinFlair(draft().base), undefined);
  const setFlair = (patch: FlairOverrides) => update({ flair: compactFlair({ ...ownFlair(), ...patch }) });
  const labelOf = (list: readonly { id: string; label: string }[], id: string) => list.find((item) => item.id === id)?.label ?? id;
  const gibList = (list: readonly GibAccessory[]) => (list.length ? list.map((name) => GIB_ACCESSORY_LABEL[name]).join(", ") : "ninguno");
  const toggleGib = (name: GibAccessory) => {
    const now = ownFlair().gib ?? baseFlair().gib;
    const on = now.includes(name);
    setFlair({ gib: GIB_ACCESSORIES.filter((item) => (item === name ? !on : now.includes(item))) });
  };
  const setColor = (name: string, value: string | null) => {
    const colors = { ...draft().colors };
    if (value === null) delete colors[name];
    else colors[name] = value;
    // A new accent brings its own readable label unless the label was chosen too.
    if (name === "--accent" && value !== null && !saved()?.colors["--accent-fg"]) delete colors["--accent-fg"];
    setBad({ ...bad(), [name]: "" });
    update({ colors }, `color:${name}`);
  };
  /** Bold/italic/underline of a syntax token: `value` true/false sets it, null goes back to the base's. */
  const setStyle = (name: string, key: keyof TextStyle, value: boolean | null) => {
    const own = { ...(draft().styles[name] ?? {}) };
    if (value === null) delete own[key];
    else own[key] = value;
    update({ styles: sanitizeStyles({ ...draft().styles, [name]: own }) });
  };
  const styleOf = (name: string): Required<TextStyle> => ({ ...baseStyle(name), ...draft().styles[name] });
  const setMetric = (key: keyof EditorMetrics, value: number | boolean | null) => {
    const editor = { ...draft().editor } as Record<string, number | boolean>;
    if (value === null) delete editor[key];
    else editor[key] = value;
    update({ editor: editor as EditorMetrics }, `editor:${key}`);
  };
  /** Takes a token back to its base: colour and, for syntax tokens, its text style. */
  const resetToken = (name: string) => {
    const colors = { ...draft().colors };
    delete colors[name];
    const styles = { ...draft().styles };
    delete styles[name];
    setBad({ ...bad(), [name]: "" });
    update({ colors, styles });
  };
  const tokenChanged = (name: string) => Boolean(draft().colors[name] || draft().styles[name]);
  const groupChanged = (id: string) =>
    (TOKEN_GROUPS.find((item) => item.id === id)?.tokens.some((token) => tokenChanged(token.name)) ?? false) ||
    (id === "editor" && Object.keys(draft().editor).length > 0);
  /** Takes every token of a group (and the editor metrics with the Editor group) back to the base's. */
  const resetGroup = (id: string) => {
    const names = new Set(TOKEN_GROUPS.find((item) => item.id === id)?.tokens.map((token) => token.name) ?? []);
    const colors = Object.fromEntries(Object.entries(draft().colors).filter(([name]) => !names.has(name)));
    const styles = Object.fromEntries(Object.entries(draft().styles).filter(([name]) => !names.has(name)));
    update({ colors, styles, ...(id === "editor" ? { editor: {} } : {}) });
  };

  /** The tokens the search finds (label, name or group), or null with no search. */
  const found = createMemo((): { group: string; token: TokenInfo }[] | null => {
    const words = fold(query().trim()).split(/\s+/).filter(Boolean);
    if (!words.length) return null;
    return TOKEN_GROUPS.flatMap((item) =>
      item.tokens.filter((token) => {
        const text = fold(`${token.label} ${token.name} ${item.label}`);
        return words.every((word) => text.includes(word));
      }).map((token) => ({ group: item.label, token })),
    );
  });
  /** What «Copiar de…» and the reset button act on: the search results, the group shown, or every token. */
  const scope = (): string[] => {
    const hits = found();
    if (hits) return hits.map((hit) => hit.token.name);
    const item = TOKEN_GROUPS.find((entry) => entry.id === group());
    return (item ? item.tokens : TOKEN_GROUPS.flatMap((entry) => entry.tokens)).map((token) => token.name);
  };
  const scopeLabel = () => (found() ? "los tokens encontrados" : TOKEN_GROUPS.find((entry) => entry.id === group())?.label ?? "todos los colores");

  /** The colours `theme` comes to, read by showing it for a moment (no paint happens in between). */
  const tokensOf = (theme: CustomTheme): Record<string, string> => {
    setThemeDraft(plainClone(theme));
    applyTheme();
    return readTokens();
  };
  /** Copies the tokens in scope (and their text styles, and the editor metrics with the Editor group) from another theme. */
  function copyFrom(key: string) {
    const current = draft();
    const source = key.startsWith("b:") ? blankTheme("copy", "", key.slice(2) as BuiltinTheme) : customThemeById(key.slice(2));
    if (!source) return;
    const names = scope();
    const fromValues = tokensOf(complete(source));
    const baseValues = tokensOf(blankTheme("base", "", current.base));
    setThemeDraft(plainClone(current));
    applyTheme();
    const colors = { ...current.colors };
    const styles = { ...current.styles };
    for (const name of names) {
      const value = fromValues[name];
      if (!value) continue;
      if (value === baseValues[name]) delete colors[name];
      else colors[name] = value;
      if (STYLE_TOKENS.has(name)) {
        if (source.styles?.[name]) styles[name] = { ...source.styles[name] };
        else delete styles[name];
      }
    }
    const withEditor = !found() && (group() === "editor" || !TOKEN_GROUPS.some((entry) => entry.id === group()));
    update({ colors, styles: sanitizeStyles(styles), ...(withEditor ? { editor: { ...(source.editor ?? {}) } } : {}) });
    const label = key.startsWith("b:") ? BUILTIN_THEMES.find((item) => item.id === key.slice(2))?.label : source.name;
    notify(`Copiado de «${label}»: ${scopeLabel()}`, "success", "Deshacer (Ctrl+Z) lo devuelve como estaba.");
  }

  async function leaveChanges(): Promise<boolean> {
    if (!dirty()) return true;
    return confirmDialog("¿Descartar los cambios del tema?", `«${draft().name}» tiene cambios sin guardar.`, "Descartar", true);
  }

  async function switchTo(theme: CustomTheme, isSaved: boolean) {
    if (!(await leaveChanges())) return;
    load(theme, isSaved);
    setBad({});
  }

  async function save(use: boolean) {
    const theme = { ...draft(), name: uniqueThemeName(draft().name, names(draft().id)) };
    await saveCustomTheme(theme, use);
    load(theme, true);
  }

  /**
   * «Proponer este tema al proyecto»: checks the theme, saves it and offers to export it (desktop), copies its JSON
   * and opens the GitHub form (.github/ISSUE_TEMPLATE/theme_submission.yml) with its name, author and description.
   */
  async function propose() {
    const theme = { ...draft(), name: uniqueThemeName(draft().name, names(draft().id)) };
    const problems = themeProposalProblems(theme);
    if (problems.length) {
      notify("El tema aún no se puede proponer", "error", problems.join(" "));
      return;
    }
    const low = lowContrast();
    const ok = await confirmDialog(
      `¿Proponer «${theme.name}» al proyecto?`,
      `${isTauri() ? "El tema se guarda, puedes exportarlo a un fichero .celer-theme.json y " : ""}su JSON queda copiado en el portapapeles. ` +
        "Se abre en GitHub el formulario «Proponer un tema» con el nombre, el autor y la descripción ya puestos: pega el JSON en el campo «Tema (JSON)» " +
        "y arrastra al campo «Imágenes» las capturas o imágenes que el tema necesite. Cuando se revise y se acepte, el tema llega a Celer en la siguiente versión." +
        (low ? ` Ojo: ${low === 1 ? "1 par de colores no llega" : `${low} pares de colores no llegan`} al contraste AA; conviene corregirlo antes.` : ""),
      "Abrir GitHub",
    );
    if (!ok) return;
    if (isTauri()) {
      if (dirty() || !saved()) await save(false);
      await exportCustomTheme(theme);
    }
    let copied = true;
    try {
      await navigator.clipboard.writeText(exportThemeJson(theme));
    } catch {
      copied = false;
    }
    try {
      await openLink(themeSubmissionUrl(theme));
    } catch (err) {
      notify("No se pudo abrir GitHub", "error", String(err));
      return;
    }
    if (copied) notify("JSON del tema copiado al portapapeles", "success", "Pégalo en el campo «Tema (JSON)» del formulario; las imágenes van en «Imágenes».");
    else notify("No se pudo copiar el JSON del tema", "error", "Expórtalo a un fichero y pega su contenido en el campo «Tema (JSON)» del formulario.");
  }

  async function remove() {
    const current = saved();
    if (!current) {
      // Never saved: there is nothing to delete, only the draft to drop.
      const other = state.settings.customThemes[0];
      load(other ?? fresh(draft().base), !!other);
      return;
    }
    if (!(await deleteCustomTheme(current))) return;
    const other = state.settings.customThemes[0];
    load(other ?? fresh(current.base), !!other);
  }

  async function back() {
    if (!(await leaveChanges())) return;
    setThemeLeaveGuard(null);
    setState("settingsSection", "appearance");
  }

  const lowContrast = createMemo(() => CONTRAST_PAIRS.filter((pair) => {
    const ratio = pairRatio(pair, values());
    return ratio !== null && ratio < pair.min;
  }).length);
  /** The pairs below their minimum, by token (both sides): shown under the token's row. */
  const lowByToken = createMemo(() => {
    const out = new Map<string, { other: string; ratio: number; min: number }[]>();
    for (const pair of CONTRAST_PAIRS) {
      const ratio = pairRatio(pair, values());
      if (ratio === null || ratio >= pair.min) continue;
      for (const [token, other] of [[pair.fg, pair.bg], [pair.bg, pair.fg]]) out.set(token, [...(out.get(token) ?? []), { other, ratio, min: pair.min }]);
    }
    return out;
  });

  // Ctrl+Z / Ctrl+Y (Ctrl+Mayús+Z) undo and redo the theme's changes, except inside a text field (its own undo).
  const onKeyDown = (event: KeyboardEvent) => {
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
    const target = event.target as HTMLElement;
    if (target.matches("input:not([type=range]):not([type=checkbox]):not([type=color]), textarea")) return;
    const key = event.key.toLowerCase();
    if (key === "z" && !event.shiftKey) undo();
    else if (key === "y" || (key === "z" && event.shiftKey)) redo();
    else return;
    event.preventDefault();
    event.stopPropagation();
  };

  const copyOptions = () => [
    ...BUILTIN_THEMES.map((theme) => ({ key: `b:${theme.id}`, label: theme.label })),
    ...state.settings.customThemes.filter((theme) => theme.id !== draft().id).map((theme) => ({ key: `c:${theme.id}`, label: theme.name })),
  ];

  /** One token: colour (swatch and value), text style for syntax tokens, reset, and its contrast problems. */
  const TokenRow = (props: { token: TokenInfo; group?: string }): JSX.Element => {
    const name = props.token.name;
    const own = () => draft().colors[name];
    const shown = () => own() ?? values()[name] ?? "";
    const hex = () => {
      const parsed = parseColor(values()[name] ?? "");
      return parsed ? toHex(parsed) : "#000000";
    };
    const lows = () => lowByToken().get(name) ?? [];
    return (
      <div class="te-token" classList={{ changed: tokenChanged(name), invalid: Boolean(bad()[name]), low: lows().length > 0 }}>
        <label class="te-swatch" title="Elegir el color" style={{ background: values()[name] }}>
          <input
            type="color"
            value={hex()}
            onInput={(event) => {
              // A translucent token keeps its transparency (a fully transparent one becomes visible).
              const alpha = parseColor(values()[name] ?? "")?.a ?? 1;
              const picked = event.currentTarget.value;
              const c = parseColor(picked)!;
              setColor(name, alpha > 0 && alpha < 1 ? `rgb(${c.r} ${c.g} ${c.b} / ${+alpha.toFixed(3)})` : picked);
            }}
          />
        </label>
        <span class="te-label">
          <span class="te-label-text" title={props.token.label}>{props.token.label}</span>
          <code>{props.group ? `${props.group} · ${name}` : name}</code>
        </span>
        <span class="te-styles">
          <Show when={STYLE_TOKENS.has(name)}>
            <For each={TEXT_STYLES}>
              {(item) => (
                <button
                  type="button"
                  class={`te-style te-style-${item.key}`}
                  classList={{ on: styleOf(name)[item.key], own: draft().styles[name]?.[item.key] !== undefined }}
                  title={item.label}
                  aria-pressed={styleOf(name)[item.key]}
                  onClick={() => {
                    const next = !styleOf(name)[item.key];
                    setStyle(name, item.key, next === baseStyle(name)[item.key] ? null : next);
                  }}
                >
                  {item.short}
                </button>
              )}
            </For>
          </Show>
        </span>
        <input
          class="te-value"
          spellcheck={false}
          value={own() ?? ""}
          placeholder={shown()}
          aria-label={`${props.token.label}: color`}
          onChange={(event) => {
            const value = event.currentTarget.value.trim();
            if (!value) setColor(name, null);
            else if (validColor(value)) setColor(name, value);
            else setBad({ ...bad(), [name]: value });
          }}
        />
        <button type="button" class="icon-btn tiny" title="Volver al tema base" disabled={!tokenChanged(name)} onClick={() => resetToken(name)}>
          <RotateCcw size={12} />
        </button>
        <Show when={bad()[name]}>
          <small class="te-token-note bad">«{bad()[name]}» no es un color válido (#rrggbb, rgb(), hsl(), color-mix()…).</small>
        </Show>
        <Show when={lows().length}>
          <small class="te-token-note">
            <TriangleAlert size={11} />
            {lows().map((low) => `${low.ratio.toFixed(1)}:1 con «${TOKEN_LABEL.get(low.other) ?? low.other}» (mínimo ${low.min}:1)`).join(" · ")}
          </small>
        </Show>
      </div>
    );
  };

  /** Reset and «Copiar de…» for what is shown (a group, the search results, or the whole theme). */
  const ScopeBar = () => (
    <div class="te-scope">
      <select
        class="te-copy"
        title={`Copiar ${scopeLabel()} de otro tema`}
        value=""
        onChange={(event) => {
          const key = event.currentTarget.value;
          event.currentTarget.value = "";
          if (key) copyFrom(key);
        }}
      >
        <option value="">Copiar de otro tema…</option>
        <For each={copyOptions()}>{(item) => <option value={item.key}>{item.label}</option>}</For>
      </select>
      <span class="spacer" />
      <Show when={!found() && TOKEN_GROUPS.some((entry) => entry.id === group())}>
        <button type="button" class="btn tiny" disabled={!groupChanged(group())} onClick={() => resetGroup(group())}>
          <RotateCcw size={12} /> Restablecer el grupo
        </button>
      </Show>
    </div>
  );

  return (
    <div class="theme-editor" onKeyDown={onKeyDown}>
      <div class="te-head">
        <button type="button" class="btn tiny" onClick={() => void back()}>← Apariencia</button>
        <select
          class="te-pick"
          title="Tema que se edita"
          value={draft().id}
          onChange={(event) => {
            const id = event.currentTarget.value;
            const theme = customThemeById(id);
            if (theme) void switchTo(theme, true);
            event.currentTarget.value = draft().id;
          }}
        >
          <Show when={!saved()}><option value={draft().id}>{draft().name} (sin guardar)</option></Show>
          <For each={state.settings.customThemes}>{(theme) => <option value={theme.id}>{theme.name}</option>}</For>
        </select>
        <input class="te-name" aria-label="Nombre del tema" value={draft().name} maxLength={60} onInput={(event) => update({ name: event.currentTarget.value }, "name")} />
        <button type="button" class="icon-btn" title="Deshacer (Ctrl+Z)" disabled={!undoStack().length} onClick={undo}><Undo2 size={15} /></button>
        <button type="button" class="icon-btn" title="Rehacer (Ctrl+Y)" disabled={!redoStack().length} onClick={redo}><Redo2 size={15} /></button>
        <span class="spacer" />
        <button type="button" class="btn tiny te-propose" title="Proponer este tema al proyecto (GitHub)" onClick={() => void propose()}><Send size={13} /> Proponer al proyecto</button>
        <button type="button" class="icon-btn" title="Tema nuevo" onClick={() => void switchTo(fresh(draft().base), false)}><Plus size={15} /></button>
        <button type="button" class="icon-btn" title="Duplicar" onClick={() => void switchTo(duplicateTheme(draft(), newThemeId(), state.settings.customThemes.map((t) => t.name)), false)}><Copy size={15} /></button>
        <button type="button" class="icon-btn" title="Importar un tema (JSON)" onClick={() => void (async () => {
          if (!(await leaveChanges())) return;
          const theme = await importCustomTheme();
          if (theme) load(theme, true);
        })()}><Upload size={15} /></button>
        <button type="button" class="icon-btn" title="Exportar a un fichero (JSON)" onClick={() => void exportCustomTheme(draft())}><Download size={15} /></button>
        <button type="button" class="icon-btn danger" title="Borrar el tema" onClick={() => void remove()}><Trash2 size={15} /></button>
      </div>

      <div class="te-layout">
        <div class="te-controls">
          <div class="te-search">
            <Search size={13} />
            <input
              type="search"
              placeholder="Buscar un color o un token (cursor, NULL, comentarios…)"
              aria-label="Buscar un color o un token"
              value={query()}
              onInput={(event) => setQuery(event.currentTarget.value)}
              onKeyDown={(event) => {
                if (event.key === "Escape" && query()) {
                  event.stopPropagation();
                  setQuery("");
                }
              }}
            />
            <Show when={query()}>
              <button type="button" class="icon-btn tiny" title="Borrar la búsqueda" onClick={() => setQuery("")}><X size={12} /></button>
            </Show>
          </div>
          <div class="te-groups" role="tablist">
            <button type="button" role="tab" classList={{ on: !found() && group() === "general" }} onClick={() => { setQuery(""); setGroup("general"); }}>General</button>
            <button type="button" role="tab" classList={{ on: !found() && group() === "style" }} onClick={() => { setQuery(""); setGroup("style"); }}>
              Estilo
              <Show when={Object.keys(ownFlair()).length > 0}><i class="te-changed" title="Con cambios" /></Show>
            </button>
            <For each={TOKEN_GROUPS}>
              {(item) => (
                <button type="button" role="tab" classList={{ on: !found() && group() === item.id }} onClick={() => { setQuery(""); setGroup(item.id); }}>
                  {item.label}
                  <Show when={groupChanged(item.id)}><i class="te-changed" title="Con cambios" /></Show>
                </button>
              )}
            </For>
          </div>
          <div class="te-fields">
            <Show when={found()}>
              {(hits) => (
                <>
                  <ScopeBar />
                  <Show when={hits().length} fallback={<p class="te-empty">Ningún token coincide con «{query().trim()}». Prueba con «fondo», «texto», «cursor» o un nombre como --grid-null.</p>}>
                    <For each={hits()}>{(hit) => <TokenRow token={hit.token} group={hit.group} />}</For>
                  </Show>
                </>
              )}
            </Show>
            <Show when={!found() && group() === "general"}>
              <label class="field">
                <span>Autor</span>
                <input value={draft().author} maxLength={60} placeholder="Tu nombre o usuario de GitHub (opcional)" onInput={(event) => update({ author: event.currentTarget.value }, "author")} />
              </label>
              <label class="field">
                <span>Descripción</span>
                <textarea rows={2} value={draft().description} maxLength={300} placeholder="Qué tiene de especial (opcional; se usa al proponerlo al proyecto)" onInput={(event) => update({ description: event.currentTarget.value }, "description")} />
              </label>
              <label class="field">
                <span>Tema base</span>
                <select value={draft().base} onChange={(event) => update({ base: event.currentTarget.value as BuiltinTheme })}>
                  <For each={BUILTIN_THEMES}>{(theme) => <option value={theme.id}>{theme.label}</option>}</For>
                </select>
                <small class="field-hint">Lo que no cambies se toma de él; también decide si el tema es claro u oscuro.</small>
              </label>
              <label class="field">
                <span>Fuente de la interfaz</span>
                <input list="te-ui-fonts" placeholder="Inter (la de serie)" value={draft().uiFont} onChange={(event) => update({ uiFont: event.currentTarget.value.trim() })} />
                <datalist id="te-ui-fonts"><For each={UI_FONTS}>{(font) => <option value={font} />}</For></datalist>
              </label>
              <label class="field">
                <span>Fuente del editor y de las tablas</span>
                <input list="te-mono-fonts" placeholder="JetBrains Mono (la de serie)" value={draft().editorFont} onChange={(event) => update({ editorFont: event.currentTarget.value.trim() })} />
                <datalist id="te-mono-fonts"><For each={EDITOR_FONTS}>{(font) => <option value={font} />}</For></datalist>
              </label>
              <Range
                label="Radio de las esquinas"
                value={draft().radius}
                fallback={8}
                range={RADIUS_RANGE}
                onChange={(radius) => update({ radius }, "radius")}
              />
              <Range
                label="Altura de las filas de resultados"
                value={draft().rowHeight}
                fallback={state.settings.density === "comfortable" ? 28 : 24}
                range={ROW_RANGE}
                hint="Sin fijar, la da Densidad."
                onChange={(rowHeight) => update({ rowHeight }, "rowHeight")}
              />
              <label class="field">
                <span>Sombras</span>
                <select value={draft().shadow} onChange={(event) => update({ shadow: event.currentTarget.value as ShadowLevel })}>
                  <For each={SHADOWS}>{(item) => <option value={item.id}>{item.label}</option>}</For>
                </select>
              </label>
              <label class="field">
                <span>Velocidad de las animaciones</span>
                <select value={String(draft().motionScale)} onChange={(event) => update({ motionScale: Number(event.currentTarget.value) })}>
                  <For each={MOTION_SPEEDS}>{(item) => <option value={String(item.value)}>{item.label}</option>}</For>
                </select>
                <small class="field-hint">Con Animaciones en «Reducidas» casi no hay movimiento, sea cual sea la velocidad.</small>
              </label>
            </Show>
            <Show when={!found() && group() === "style"}>
              <label class="field">
                <span>Cargadores</span>
                <select value={ownFlair().loader ?? ""} onChange={(event) => setFlair({ loader: (event.currentTarget.value || undefined) as LoaderStyle | undefined })}>
                  <option value="">Los del tema base ({labelOf(LOADER_STYLES, baseFlair().loader)})</option>
                  <For each={LOADER_STYLES}>{(item) => <option value={item.id}>{item.label}</option>}</For>
                </select>
                <small class="field-hint">Indicadores de carga, barras de progreso y la pantalla de inicio. Sus colores, en «Logo y efectos».</small>
              </label>
              <label class="field">
                <span>Adorno de las barras de progreso</span>
                <select value={ownFlair().rider ?? ""} onChange={(event) => setFlair({ rider: (event.currentTarget.value || undefined) as RiderId | undefined })}>
                  <option value="">El del tema base ({labelOf(RIDERS, baseFlair().rider)})</option>
                  <For each={RIDERS}>{(item) => <option value={item.id}>{item.label}</option>}</For>
                </select>
              </label>
              <label class="field">
                <span>Frases de la pantalla de inicio</span>
                <select value={ownFlair().splash ?? ""} onChange={(event) => setFlair({ splash: (event.currentTarget.value || undefined) as SplashSetId | undefined })}>
                  <option value="">Las del tema base ({labelOf(SPLASH_SETS, baseFlair().splash)})</option>
                  <For each={SPLASH_SETS}>{(item) => <option value={item.id}>{item.label}</option>}</For>
                </select>
              </label>
              <label class="field">
                <span>Icono de la aplicación</span>
                <select
                  value={ownFlair().appIcon === undefined ? "" : ownFlair().appIcon ? "brand" : "celer"}
                  onChange={(event) => setFlair({ appIcon: event.currentTarget.value === "" ? undefined : event.currentTarget.value === "brand" })}
                >
                  <option value="">El del tema base ({baseFlair().appIcon ? "con los colores del logo" : "el de Celer"})</option>
                  <option value="brand">Con los colores del logo</option>
                  <option value="celer">El de Celer</option>
                </select>
                <small class="field-hint">En la barra de título, la barra de tareas y la pestaña del navegador.</small>
              </label>
              <fieldset class="te-fieldset">
                <legend>Lo que el tema pone a Gib</legend>
                <label class="check">
                  <input type="checkbox" checked={ownFlair().gib === undefined} onChange={(event) => setFlair({ gib: event.currentTarget.checked ? undefined : [...baseFlair().gib] })} />
                  <span>Lo del tema base ({gibList(baseFlair().gib)})</span>
                </label>
                <Show when={ownFlair().gib !== undefined}>
                  <div class="te-chips">
                    <For each={GIB_ACCESSORIES}>
                      {(name) => (
                        <label class="check">
                          <input type="checkbox" checked={(ownFlair().gib ?? []).includes(name)} onChange={() => toggleGib(name)} />
                          <span>{GIB_ACCESSORY_LABEL[name]}</span>
                        </label>
                      )}
                    </For>
                  </div>
                </Show>
                <small class="field-hint">Se suma a lo que le hayas puesto en Apariencia › Gib.</small>
              </fieldset>
            </Show>
            <For each={TOKEN_GROUPS}>
              {(item) => (
                <Show when={!found() && group() === item.id}>
                  <ScopeBar />
                  <Show when={item.id === "editor"}>
                    <fieldset class="te-fieldset te-metrics">
                      <legend>Letra y cursor del editor SQL</legend>
                      <For each={EDITOR_METRICS}>
                        {(metric) => (
                          <Range
                            label={metric.label}
                            value={draft().editor[metric.key] ?? null}
                            fallback={metric.key === "fontSize" ? state.settings.editorFontSize : metric.fallback}
                            range={metric}
                            step={metric.step}
                            unit={metric.unit}
                            onChange={(value) => setMetric(metric.key, value)}
                          />
                        )}
                      </For>
                      <label class="field">
                        <span>Ligaduras (=&gt; ≠ …)</span>
                        <select
                          value={draft().editor.ligatures === undefined ? "" : draft().editor.ligatures ? "on" : "off"}
                          onChange={(event) => setMetric("ligatures", event.currentTarget.value === "" ? null : event.currentTarget.value === "on")}
                        >
                          <option value="">Las de la fuente</option>
                          <option value="on">Activadas</option>
                          <option value="off">Desactivadas</option>
                        </select>
                      </label>
                      <small class="field-hint">La familia de letra está en General («Fuente del editor y de las tablas»). Sin fijar, el tamaño es el de Ajustes › Editor.</small>
                    </fieldset>
                  </Show>
                  <For each={item.tokens}>{(token) => <TokenRow token={token} />}</For>
                </Show>
              )}
            </For>
          </div>
        </div>
        <div class="te-side">
          <ThemePreview />
          <div class="te-contrast">
            <div class="te-contrast-head">
              <b>Contraste</b>
              <Show when={lowContrast()} fallback={<span class="te-ok">Todo cumple AA</span>}>
                <span class="te-warn"><TriangleAlert size={13} /> {lowContrast() === 1 ? "1 par por debajo de AA" : `${lowContrast()} pares por debajo de AA`}</span>
              </Show>
            </div>
            <ul>
              <For each={CONTRAST_PAIRS}>
                {(pair) => {
                  const ratio = () => pairRatio(pair, values());
                  const low = () => ratio() !== null && ratio()! < pair.min;
                  return (
                    <li classList={{ low: low() }} title={`${pair.fg} sobre ${pair.bg} · mínimo ${pair.min}:1`}>
                      <span class="te-aa" style={{ color: values()[pair.fg], background: values()[pair.bg] }}>Aa</span>
                      <span class="te-pair">{pair.label}</span>
                      <span class="te-ratio">{ratio() === null ? "—" : `${ratio()!.toFixed(1)}:1`}</span>
                      <span class="te-level" classList={{ low: low() }}>{ratio() === null ? "" : low() ? "Bajo" : wcagLevel(ratio()!) || "OK"}</span>
                    </li>
                  );
                }}
              </For>
            </ul>
          </div>
        </div>
      </div>

      <footer class="te-foot">
        <span class="muted small">{dirty() ? "Cambios sin guardar: lo que ves es una vista previa." : saved() ? "Guardado." : "Tema nuevo: guárdalo para conservarlo."}</span>
        <span class="spacer" />
        <button type="button" class="btn" disabled={!dirty()} onClick={() => commit(plainClone(pristine()))}>Descartar cambios</button>
        <button type="button" class="btn" disabled={!dirty() && !!saved()} onClick={() => void save(false)}>Guardar</button>
        <button type="button" class="btn primary" disabled={!dirty() && state.settings.theme === choiceOf(draft())} onClick={() => void save(true)}>Guardar y usar</button>
      </footer>
    </div>
  );
}

function pairRatio(pair: (typeof CONTRAST_PAIRS)[number], values: Record<string, string>): number | null {
  const fg = values[pair.fg];
  const bg = values[pair.bg];
  if (!fg || !bg) return null;
  return contrastOf(fg, bg, values[pair.under ?? "--bg"] || "#ffffff");
}

function Range(props: {
  label: string;
  value: number | null;
  fallback: number;
  range: { min: number; max: number };
  step?: number;
  unit?: string;
  hint?: string;
  onChange: (value: number | null) => void;
}) {
  const shown = () => props.value ?? props.fallback;
  const unit = () => props.unit ?? "px";
  return (
    <div class="field te-range">
      <span>{props.label}</span>
      <div class="te-range-row">
        <input
          type="range"
          min={props.range.min}
          max={props.range.max}
          step={props.step ?? 1}
          value={shown()}
          aria-label={props.label}
          onInput={(event) => props.onChange(Number(event.currentTarget.value))}
        />
        <span class="te-range-value" classList={{ own: props.value !== null }}>
          {unit() === "×" ? `${shown().toFixed(2)}×` : `${+shown().toFixed(1)} ${unit()}`}
        </span>
        <button type="button" class="icon-btn tiny" title="El del tema base" disabled={props.value === null} onClick={() => props.onChange(null)}>
          <RotateCcw size={12} />
        </button>
      </div>
      <Show when={props.hint}><small class="field-hint">{props.hint}</small></Show>
    </div>
  );
}