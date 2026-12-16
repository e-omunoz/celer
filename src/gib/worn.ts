// What every Gib on the page wears unless he has his own set (the settings preview, the lab): the user's outfit with
// the theme's where the user follows it, set by state.ts (applyTheme) whenever the settings or the theme change.
// Outside the app (the installer) nobody sets it and Gib wears nothing.
import { createSignal } from "solid-js";
import type { GibAccessory } from "./accessories";

const [worn, setWorn] = createSignal<readonly GibAccessory[]>([], { equals: (a, b) => a.length === b.length && a.every((item, i) => item === b[i]) });

export const gibWorn = worn;
export const setGibWorn = setWorn;
