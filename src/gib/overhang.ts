import { createSignal } from "solid-js";

/**
 * How far Gib's drawing rises above the status bar (px; 0 while he is hidden), measured by the companion
 * (Companion.tsx). The grid keeps that much empty room under its last row (Grid.tsx), so his head never hides it.
 */
export const [gibOverhang, setGibOverhang] = createSignal(0);
