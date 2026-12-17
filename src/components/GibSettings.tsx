// Settings › Apariencia › Gib: how he looks (colour, accessories, name, the companion's pose) with a live preview, and
// how present he is (on/off, frequency, reactions, idle activities, tips, eyes, where he appears).
import { createSignal, For, onCleanup, Show, type JSX } from "solid-js";
import { Gib, type GibMood } from "../gib/Gib";
import { GIB_ACCESSORY_LABEL, GIB_SLOT_HINT, GIB_SLOT_LABEL, GIB_SLOTS, gibSlotItems, themeItemFor, wornAccessories, type GibChoice, type GibOutfit, type GibSlot } from "../gib/accessories";
import { COMPANION_POSES, GIB_NAME_MAX, GIB_PLACES, gibDisplayName, gibTint, type GibFrequency, type GibPlace, type GibPose, type GibPrefs } from "../gib/prefs";
import { REACTIONS_PER_HOUR } from "../gib/reactions";
import { activeFlair, saveGib, state } from "../state";
import { ACCENTS } from "../types";

/** The pose each slot's tiles show him in: the head close up, the hand and the back on the standing pose. */
const TILE_POSE: Record<GibSlot, GibPose> = { head: "icon", eyes: "icon", face: "icon", neck: "icon", hand: "poker", back: "poker" };
const POSE_LABEL: Record<GibPose, string> = { poker: "De pie", monday: "Recién levantado", icon: "Solo la cabeza", laptop: "Con el portátil" };
const CLASSIC = "#1B1C21";
const FREQUENCY_LABEL: Record<GibFrequency, string> = { rare: "Poco", normal: "Normal", often: "A menudo" };
const PLACE_LABEL: Record<GibPlace, string> = {
  companion: "En la barra de estado (el compañero)",
  empty: "En los estados vacíos y el asistente de IA",
  splash: "Al arrancar Celer",
  overlays: "En las esperas, la guía y los diálogos",
};

export function GibSettings() {
  const look = () => state.settings.gib;
  const [mood, setMood] = createSignal<GibMood>("idle");
  let moodTimer = 0;
  onCleanup(() => window.clearTimeout(moodTimer));

  /** The preview reacts to every change, so the choice is seen on him at once. */
  const react = (next: GibMood, ms = 1400) => {
    window.clearTimeout(moodTimer);
    setMood(next);
    moodTimer = window.setTimeout(() => setMood("idle"), ms);
  };
  const save = (patch: Partial<GibPrefs>, reaction: GibMood = "happy") => {
    void saveGib(patch);
    react(reaction);
  };
  const toggle = (key: "reactions" | "idle" | "tips" | "eyes", label: string, hint: string): JSX.Element => (
    <label class="check gib-check">
      <input type="checkbox" data-gib-pref={key} checked={look()[key]} onChange={(event) => save({ [key]: event.currentTarget.checked }, event.currentTarget.checked ? "happy" : "ok")} />
      <span>
        {label} <small>{hint}</small>
      </span>
    </label>
  );
  // Accessories: one choice per slot (src/gib/accessories.ts); «Del tema» follows what the current theme brings.
  const outfit = () => look().outfit;
  const themeOutfit = () => activeFlair().gib;
  const wearing = (next: GibOutfit = outfit()) => wornAccessories(next, themeOutfit());
  const choose = (slot: GibSlot, choice: GibChoice) => save({ outfit: { ...outfit(), [slot]: choice } }, choice === "none" ? "ok" : "love");
  const setAll = (choice: "none" | "theme") =>
    save({ outfit: Object.fromEntries(GIB_SLOTS.map((slot) => [slot, choice])) as GibOutfit }, choice === "none" ? "ok" : "happy");
  const allAre = (choice: GibChoice) => GIB_SLOTS.every((slot) => outfit()[slot] === choice);
  const themeLabel = (slot: GibSlot) => {
    const item = themeItemFor(themeOutfit(), slot);
    return item ? GIB_ACCESSORY_LABEL[item] : "nada";
  };
  /** A tile: a small Gib wearing the outfit with that choice in the slot, so the combination is seen before picking it. */
  const tile = (slot: GibSlot, choice: GibChoice, label: string, title: string) => (
    <button
      type="button"
      class="gib-acc-tile"
      classList={{ on: outfit()[slot] === choice, text: choice === "none" }}
      data-gib-slot={slot}
      data-gib-item={choice}
      aria-pressed={outfit()[slot] === choice}
      title={title}
      onClick={() => choose(slot, choice)}
    >
      <span class="gib-acc-pic">
        <Gib size={TILE_POSE[slot] === "icon" ? 52 : 50} pose={TILE_POSE[slot]} accessories={wearing({ ...outfit(), [slot]: choice })} tint={gibTint(look().color)} label={title} plain still />
      </span>
      <span>{label}</span>
    </button>
  );
  const color = () => look().color;
  const isPreset = () => color() === "classic" || color() === "accent" || ACCENTS.some((item) => item.value.toLowerCase() === color());

  return (
    <div class="gib-settings">
      <div class="gib-preview">
        <Gib
          size={128}
          pose={look().pose}
          mood={mood()}
          accessories={wearing()}
          tint={gibTint(look().color)}
          label={`${gibDisplayName(look())}: vista previa`}
          onClick={() => react("wave", 1800)}
        />
        <span class="gib-preview-name">{gibDisplayName(look())}</span>
      </div>
      <div class="gib-look">
        <label class="field">
          <span>Nombre en sus mensajes</span>
          <input
            type="text"
            maxLength={GIB_NAME_MAX}
            placeholder="Gib"
            value={look().name}
            onChange={(event) => save({ name: event.currentTarget.value.trim() || "Gib" }, "wave")}
          />
        </label>
        <div class="field">
          <span>Color de la corbata y los accesorios</span>
          <div class="swatches">
            <button type="button" class="swatch big classic" classList={{ on: color() === "classic" }} style={{ background: `var(--gib-tie, ${CLASSIC})` }} title="Clásico: la corbata del tema (negra si el tema no pone otra)" aria-label="Clásico, la corbata del tema" onClick={() => save({ color: "classic" })} />
            <button type="button" class="swatch big follow" classList={{ on: color() === "accent" }} style={{ background: "var(--accent)" }} title="Como el color de acento" aria-label="Como el color de acento" onClick={() => save({ color: "accent" })}>
              <span aria-hidden="true">A</span>
            </button>
            <For each={ACCENTS}>
              {(item) => <button type="button" class="swatch big" classList={{ on: color() === item.value.toLowerCase() }} style={{ background: item.value }} title={item.name} aria-label={item.name} onClick={() => save({ color: item.value.toLowerCase() })} />}
            </For>
            <label class="swatch big custom" classList={{ on: !isPreset() }} title="Personalizado">
              <input type="color" value={isPreset() ? "#3b82f6" : color()} onChange={(event) => save({ color: event.currentTarget.value.toLowerCase() })} />
            </label>
          </div>
        </div>
        <div class="field gib-acc">
          <div class="gib-acc-head">
            <span>Accesorios</span>
            <button type="button" class="btn tiny" data-gib-acc-all="theme" disabled={allAre("theme")} title="Cada parte lleva lo que trae el tema elegido" onClick={() => setAll("theme")}>
              Todo del tema
            </button>
            <button type="button" class="btn tiny" data-gib-acc-all="none" disabled={allAre("none")} title="Sin nada en ninguna parte, tampoco lo del tema" onClick={() => setAll("none")}>
              Quitar todo
            </button>
          </div>
          <span class="field-hint">Uno por parte, combinables. «Del tema» lleva lo que pone el tema activo; lo que elijas aquí manda sobre el tema.</span>
          <For each={GIB_SLOTS}>
            {(slot) => (
              <div class="gib-acc-slot" data-gib-slot={slot}>
                <div class="gib-acc-slot-name">
                  <b>{GIB_SLOT_LABEL[slot]}</b>
                  <Show when={GIB_SLOT_HINT[slot]}>
                    <small>{GIB_SLOT_HINT[slot]}</small>
                  </Show>
                </div>
                <div class="gib-acc-tiles">
                  {tile(slot, "theme", "Del tema", `Lo que pone el tema activo: ${themeLabel(slot)}`)}
                  {tile(slot, "none", "Ninguno", `${GIB_SLOT_LABEL[slot]}: nada`)}
                  <For each={gibSlotItems(slot)}>{(item) => tile(slot, item, GIB_ACCESSORY_LABEL[item], GIB_ACCESSORY_LABEL[item])}</For>
                </div>
              </div>
            )}
          </For>
        </div>        <div class="field">
          <span>Postura en la barra de estado</span>
          <div class="seg">
            <For each={COMPANION_POSES}>
              {(pose) => <button type="button" classList={{ on: look().pose === pose }} onClick={() => save({ pose }, "wave")}>{POSE_LABEL[pose]}</button>}
            </For>
          </div>
        </div>
        <div class="gib-presence">
          <label class="check gib-check strong">
            <input type="checkbox" data-gib-pref="on" checked={look().on} onChange={(event) => save({ on: event.currentTarget.checked }, event.currentTarget.checked ? "wave" : "sad")} />
            <span>
              Mostrar a {gibDisplayName(look())} <small>(apagado no aparece en ningún sitio ni reacciona a nada)</small>
            </span>
          </label>
          <fieldset class="gib-presence-body" disabled={!look().on}>
            <div class="field">
              <span>Cuánto se hace notar</span>
              <div class="seg">
                <For each={["rare", "normal", "often"] as GibFrequency[]}>
                  {(frequency) => (
                    <button type="button" data-gib-frequency={frequency} classList={{ on: look().frequency === frequency }} title={`Como mucho ${REACTIONS_PER_HOUR[frequency]} mensajes por hora`} onClick={() => save({ frequency }, "ok")}>
                      {FREQUENCY_LABEL[frequency]}
                    </button>
                  )}
                </For>
              </div>
              <span class="field-hint">Como mucho {REACTIONS_PER_HOUR[look().frequency]} mensajes suyos por hora, sin sonido y sin quitarte el foco.</span>
            </div>
            {toggle("reactions", "Reacciona a lo que pasa", "(consultas largas, errores, resultados vacíos, exportaciones grandes, la conexión, la hora)")}
            {toggle("idle", "Se entretiene cuando no haces nada", "(nunca mientras escribes, corre una consulta o hay un diálogo abierto)")}
            {toggle("tips", "Da consejos por su cuenta", "(con un clic en él siempre te da uno)")}
            {toggle("eyes", "Sus ojos siguen al cursor", "")}
            <div class="field">
              <span>Dónde aparece</span>
              <For each={GIB_PLACES}>
                {(place) => (
                  <label class="check">
                    <input type="checkbox" data-gib-place={place} checked={look().places[place]} onChange={(event) => save({ places: { ...look().places, [place]: event.currentTarget.checked } }, "ok")} />
                    {PLACE_LABEL[place]}
                  </label>
                )}
              </For>
            </div>
          </fieldset>
        </div>
      </div>
    </div>
  );
}
