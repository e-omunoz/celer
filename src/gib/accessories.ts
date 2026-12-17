// Gib's accessories (Settings › Apariencia › Gib, and what a theme puts on him): one item per body slot, slots
// combinable. Every drawing is in the shared coordinates of his SVG poses (docs/brand/mascot/gib-*.svg, viewBox
// 200 wide): the head is the same in every pose (eyes at 79/121, 84; nose at 111; mouth at 127; chin at 143), the neck
// at 100, 150, the right hand of the standing pose at 140, 219. Gib.tsx puts each slot's layer where it follows that
// part: head, eyes and face inside the head group (so they tilt, jump and nod with it), the neck under the chin, the
// hand inside the right forearm (it waves with it) and the back behind the body. Colours: .acc-fill takes Gib's tint
// or the accent, .acc-line strokes in it, .acc-fur follows his fur (App.css, "Gib: personalisation").
// Pure: no DOM and no Solid here, so dev/flair-check.ts and dev/gib-advice-check.ts test it under node.

export const GIB_SLOTS = ["head", "eyes", "face", "neck", "hand", "back"] as const;
export type GibSlot = (typeof GIB_SLOTS)[number];
export const GIB_SLOT_LABEL: Record<GibSlot, string> = {
  head: "Cabeza",
  eyes: "Ojos",
  face: "Cara",
  neck: "Cuello",
  hand: "Mano",
  back: "Espalda",
};
/** Where a slot's items cannot be seen, said under the slot in the settings. */
export const GIB_SLOT_HINT: Partial<Record<GibSlot, string>> = {
  hand: "Se ve cuando está de pie con la mano libre (no con el portátil, recién levantado ni en el icono).",
};

/** A string of pearls around the neck, from shoulder to shoulder. */
const pearls = Array.from({ length: 13 }, (_, i) => {
  const angle = ((14 + (i * 152) / 12) * Math.PI) / 180;
  const x = 100 + 30 * Math.cos(angle);
  const y = 148 + 24 * Math.sin(angle);
  return `<circle cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${i === 6 ? 4.6 : 3.6}"/>`;
}).join("");

const wing = `<path fill="#FBFAF7" stroke="#CDD2DA" stroke-width="1.2" stroke-linejoin="round" d="M62 168C46 146 18 138 4 150c9 1 14 4 17 8-9-1-16 2-19 8 10-1 18 1 23 5-8 1-13 4-15 10 13-4 28-4 38-1-5 2-8 5-9 9 10-4 20-8 26-14z"/><path d="M18 157q16 2 32 10M14 167q18 1 36 7M20 178q14-1 28 1" stroke="#CDD2DA" stroke-width="1.1" stroke-linecap="round"/>`;

export const GIB_ITEMS = [
  // ---------------------------------------------------------------- head
  {
    id: "cap",
    slot: "head",
    label: "Gorra",
    art: `<path class="acc-fill" d="M52 50C52 22 74 10 100 10s48 12 48 40z"/><path d="M100 11v39M78 16q-9 14-9 34M122 16q9 14 9 34" stroke="#000" stroke-opacity=".16" stroke-width="1.6"/><path class="acc-fill" d="M44 50q56-10 112 0q4 6-2 9q-54-9-108 0q-6-3-2-9z"/><path d="M44 50q56-10 112 0q4 6-2 9q-54-9-108 0q-6-3-2-9z" fill="#000" fill-opacity=".22"/><circle class="acc-fill" cx="100" cy="11" r="4.2"/>`,
  },
  {
    id: "beanie",
    slot: "head",
    label: "Gorro de lana",
    art: `<path class="acc-fill" d="M52 47C50 20 74 9 100 9s50 11 48 38z"/><path d="M78 15q-8 14-8 30M100 10v35M122 15q8 14 8 30" stroke="#000" stroke-opacity=".14" stroke-width="2"/><path class="acc-fill" d="M47 42h106a4 4 0 0 1 4 4v6a4 4 0 0 1-4 4H47a4 4 0 0 1-4-4v-6a4 4 0 0 1 4-4z"/><path d="M47 42h106a4 4 0 0 1 4 4v6a4 4 0 0 1-4 4H47a4 4 0 0 1-4-4v-6a4 4 0 0 1 4-4z" fill="#000" fill-opacity=".18"/><path d="M55 44v10M65 44v10M75 44v10M85 44v10M95 44v10M105 44v10M115 44v10M125 44v10M135 44v10M145 44v10" stroke="#000" stroke-opacity=".16" stroke-width="2"/><circle cx="100" cy="8" r="9" fill="#F7F3EC"/><path d="M95 4q4-3 8-1" stroke="#000" stroke-opacity=".1" stroke-width="2" stroke-linecap="round"/>`,
  },
  {
    id: "tophat",
    slot: "head",
    label: "Chistera",
    // The black hat gets a mid-grey rim behind it (the same shapes, stroked), the counterpart of the chef's hat: on a
    // dark tile or background only its band showed.
    art: `<g fill="#23242A" stroke="#7D838E" stroke-width="3.2" stroke-linejoin="round"><path d="M74 2h52l-2 44H76z"/><path d="M46 50q54-11 108 0q4 6-2 9q-52-9-104 0q-6-3-2-9z"/></g><path fill="#23242A" d="M74 2h52l-2 44H76z"/><path class="acc-fill" d="M75.6 33h48.8l-.6 11H76.2z"/><path d="M82 6v24" stroke="#fff" stroke-opacity=".12" stroke-width="5" stroke-linecap="round"/><path fill="#23242A" d="M46 50q54-11 108 0q4 6-2 9q-52-9-104 0q-6-3-2-9z"/><path d="M50 50q50-9 100 0" stroke="#fff" stroke-opacity=".14" stroke-width="1.4"/>`,
  },
  {
    id: "cowboy",
    slot: "head",
    label: "Sombrero vaquero",
    art: `<path fill="#A0683C" d="M70 46C68 26 76 12 86 12c6 0 9 6 14 6s8-6 14-6c10 0 18 14 16 34z"/><path d="M87 15q13 9 26 0" stroke="#000" stroke-opacity=".2" stroke-width="2" stroke-linecap="round"/><path class="acc-fill" d="M70.6 37h58.8l-.4 8H71z"/><path fill="#B87A48" d="M28 38q10 18 72 14q62 4 72-14q5 15-14 21q-58 11-116 0q-19-6-14-21z"/><path d="M28 38q10 18 72 14q62 4 72-14" stroke="#7E4F2B" stroke-width="1.6" stroke-linecap="round"/>`,
  },
  {
    id: "wizard",
    slot: "head",
    label: "Gorro de mago",
    art: `<path class="acc-fill" d="M60 50Q86 38 104 16Q114 4 128 2Q118 12 120 24Q126 40 140 50z"/><path d="M60 50Q86 38 104 16Q114 4 128 2Q118 12 120 24Q126 40 140 50z" fill="#000" fill-opacity=".14"/><path class="acc-fill" d="M46 50q54-12 108 0q3 6-2 9q-52-10-104 0q-5-3-2-9z"/><path d="M46 50q54-12 108 0q3 6-2 9q-52-10-104 0q-5-3-2-9z" fill="#000" fill-opacity=".22"/><path d="M92 34l1.6 3.4 3.7.5-2.7 2.6.7 3.7-3.3-1.8-3.3 1.8.7-3.7-2.7-2.6 3.7-.5zM113 22l1.1 2.3 2.5.3-1.8 1.8.4 2.5-2.2-1.2-2.2 1.2.4-2.5-1.8-1.8 2.5-.3z" fill="#FFE27A"/><circle cx="74" cy="44" r="1.6" fill="#FFE27A"/><circle cx="128" cy="40" r="1.4" fill="#FFE27A"/>`,
  },
  {
    id: "crown",
    slot: "head",
    label: "Corona",
    art: `<path fill="#F2C14E" stroke="#C9952A" stroke-width="1.6" stroke-linejoin="round" d="M68 50 64 20l18 14 18-24 18 24 18-14-4 30z"/><path fill="#C9952A" d="M68.2 44h63.6l-.8 6H69z"/><circle cx="100" cy="35" r="4" fill="#E2546B"/><circle cx="81" cy="41" r="2.6" fill="#5BA8E6"/><circle cx="119" cy="41" r="2.6" fill="#5BA8E6"/><circle cx="64" cy="20" r="3" fill="#F2C14E"/><circle cx="100" cy="10" r="3.4" fill="#F2C14E"/><circle cx="136" cy="20" r="3" fill="#F2C14E"/><path d="M98 33q2-2 4 0" stroke="#fff" stroke-opacity=".6" stroke-width="1.2" stroke-linecap="round"/>`,
  },
  {
    id: "party",
    slot: "head",
    label: "Gorro de fiesta",
    art: `<path class="acc-fill" d="M86 44 112-2l20 40z"/><path d="M96 27h29M103 14h16" stroke="#fff" stroke-opacity=".75" stroke-width="3" stroke-linecap="round"/><path d="M84 44q24-10 50-6" stroke="#F7F3EC" stroke-width="5" stroke-linecap="round"/><circle cx="112" cy="-3" r="5" fill="#FFE27A"/>`,
  },
  {
    id: "chef",
    slot: "head",
    label: "Gorro de cocinero",
    // The white hat gets a grey silhouette behind it (the same shapes, stroked): on a light tile or background it
    // vanished, only its creases showed.
    art: `<g fill="#FBFAF7" stroke="#A9AFB9" stroke-width="3.2" stroke-linejoin="round"><circle cx="77" cy="24" r="15"/><circle cx="100" cy="15" r="17"/><circle cx="123" cy="24" r="15"/><rect x="66" y="22" width="68" height="24"/></g><g fill="#FBFAF7"><circle cx="77" cy="24" r="15"/><circle cx="100" cy="15" r="17"/><circle cx="123" cy="24" r="15"/><rect x="66" y="22" width="68" height="24"/></g><path d="M88 22q-2 10 0 22M112 22q2 10 0 22" stroke="#D9DCE2" stroke-width="1.6" stroke-linecap="round"/><path fill="#EEF0F3" stroke="#D2D6DD" stroke-width="1.4" d="M62 42h76v12H62z"/>`,
  },
  {
    id: "antennae",
    slot: "head",
    label: "Antenas",
    art: `<path d="M84 24Q78 12 68 6M116 24Q122 12 132 6" stroke="#2E3138" stroke-width="3" stroke-linecap="round"/><circle class="acc-fill" cx="67" cy="6" r="5.5"/><circle class="acc-fill" cx="133" cy="6" r="5.5"/><circle cx="65" cy="4" r="1.6" fill="#fff" fill-opacity=".6"/><circle cx="131" cy="4" r="1.6" fill="#fff" fill-opacity=".6"/>`,
  },
  {
    id: "headphones",
    slot: "head",
    label: "Cascos",
    // A mid-grey edge under the dark headband, so it does not vanish on a dark tile or background.
    art: `<path d="M27 96C25 44 58 17 100 17s75 27 73 79" stroke="#7D838E" stroke-width="10" stroke-linecap="round"/><path d="M27 96C25 44 58 17 100 17s75 27 73 79" stroke="#2E3138" stroke-width="7" stroke-linecap="round"/><rect class="acc-fill" x="15" y="76" width="25" height="40" rx="11"/><rect class="acc-fill" x="160" y="76" width="25" height="40" rx="11"/><path d="M24 84v24M176 84v24" stroke="#000" stroke-opacity=".2" stroke-width="5" stroke-linecap="round"/>`,
  },
  // ---------------------------------------------------------------- eyes
  {
    id: "glasses",
    slot: "eyes",
    label: "Gafas",
    art: `<circle class="acc-frame" cx="79" cy="85" r="16.5" fill="#BFE0FF" fill-opacity=".12" stroke-width="2.8"/><circle class="acc-frame" cx="121" cy="85" r="16.5" fill="#BFE0FF" fill-opacity=".12" stroke-width="2.8"/><path class="acc-frame" d="M95.5 84q4.5-3 9 0M62.5 82l-8-3M137.5 82l8-3" stroke-width="2.6" stroke-linecap="round"/>`,
  },
  {
    id: "sunglasses",
    slot: "eyes",
    label: "Gafas de sol",
    art: `<path fill="#1F2229" fill-opacity=".93" d="M61 73h35q2 0 1.6 3l-1.8 9c-2 9-9 14-17 14s-15-5-17-14l-1.8-9q-.4-3 1-3zM104 73h35q1.4 0 1 3l-1.8 9c-2 9-9 14-17 14s-15-5-17-14l-1.8-9q-.4-3 2.6-3z"/><path d="M96 77q4-3 8 0M61 75l-7-2M139 75l7-2" stroke="#1F2229" stroke-width="3" stroke-linecap="round"/><path d="M66 79h9M109 79h9" stroke="#fff" stroke-opacity=".5" stroke-width="2.4" stroke-linecap="round"/>`,
  },
  {
    id: "monocle",
    slot: "eyes",
    label: "Monóculo",
    art: `<circle cx="121" cy="85" r="15.5" fill="#BFE0FF" fill-opacity=".14" stroke="#D8B24A" stroke-width="2.6"/><path d="M115 76q4-3 10-1" stroke="#fff" stroke-opacity=".55" stroke-width="1.6" stroke-linecap="round"/><path d="M136 89q9 14 3 30q-3 9 2 17" stroke="#D8B24A" stroke-width="1.3" stroke-dasharray="2.2 1.6" stroke-linecap="round"/>`,
  },
  {
    id: "mask",
    slot: "eyes",
    label: "Antifaz",
    art: `<path class="acc-fill" fill-rule="evenodd" d="M50 80c8-12 26-14 38-8 6 3 18 3 24 0 12-6 30-4 38 8-2 12-10 20-24 20-10 0-16-6-26-6s-16 6-26 6c-14 0-22-8-24-20zM67 85a12 13 0 1 0 24 0a12 13 0 1 0-24 0zM109 85a12 13 0 1 0 24 0a12 13 0 1 0-24 0z"/><path d="M50 80l-13 4M150 80l13 4" stroke="#23242A" stroke-width="3" stroke-linecap="round"/>`,
  },
  {
    id: "pixel",
    slot: "eyes",
    label: "Gafas pixeladas",
    art: `<path fill="#111215" d="M56 76h88v6H56zM60 82h36v6h-4v6h-6v4H70v-4h-6v-6h-4zM104 82h36v6h-4v6h-6v4h-16v-4h-6v-6h-4z"/><path fill="#fff" d="M64 82h4v4h-4zM68 86h4v4h-4zM108 82h4v4h-4zM112 86h4v4h-4z"/><path d="M56 79l-8-2M144 79l8-2" stroke="#111215" stroke-width="3"/>`,
  },
  {
    id: "eyepatch",
    slot: "eyes",
    label: "Parche pirata",
    art: `<path d="M58 55 168 105" stroke="#1F2229" stroke-width="3" stroke-linecap="round"/><ellipse cx="121" cy="86" rx="16.5" ry="15.5" fill="#1F2229"/><path d="M112 79q6-4 12-3" stroke="#fff" stroke-opacity=".2" stroke-width="2" stroke-linecap="round"/>`,
  },
  // ---------------------------------------------------------------- face
  {
    id: "mustache",
    slot: "face",
    label: "Bigote",
    art: `<path fill="#2B1A12" stroke="#2B1A12" stroke-width="1.6" stroke-linejoin="round" d="M100 116C94 111 86 112 80 117C76 120 71 120 70 115C69 111 73 109 75 112C73 114 75 117 79 115C85 111 93 116 100 121C107 116 115 111 121 115C125 117 127 114 125 112C127 109 131 111 130 115C129 120 124 120 120 117C114 112 106 111 100 116z"/><path d="M86 115q7-1 13 3M114 115q-7-1-13 3" stroke="#fff" stroke-opacity=".18" stroke-width="1.4" stroke-linecap="round"/>`,
  },
  {
    id: "handlebar",
    slot: "face",
    label: "Bigote de manillar",
    art: `<path fill="#2B1A12" stroke="#2B1A12" stroke-width="1.2" stroke-linejoin="round" d="M100 116c-5-4-13-5-21-1-6 3-11 2-13-3-1-4 2-7 5-5-2 2-1 5 2 5 9-2 19-4 27 6 8-10 18-8 27-6 3 0 4-3 2-5 3-2 6 1 5 5-2 5-7 6-13 3-8-4-16-3-21 1z"/><path d="M84 114q8-1 15 4M116 114q-8-1-15 4" stroke="#fff" stroke-opacity=".18" stroke-width="1.3" stroke-linecap="round"/>`,
  },
  {
    id: "beard",
    slot: "face",
    label: "Barba",
    art: `<path class="acc-fur" fill-rule="evenodd" d="M64 106c2 25 16 44 36 44s34-19 36-44c-6 8-13 12-21 12-5-3-10-5-15-5s-10 2-15 5c-8 0-15-4-21-12zM91 125q9 5 18 0q-2 8-9 8q-7 0-9-8z"/><path d="M78 132q4 6 10 9M122 132q-4 6-10 9M100 138v6" stroke="#000" stroke-opacity=".16" stroke-width="1.6" stroke-linecap="round"/>`,
  },
  {
    id: "clown",
    slot: "face",
    label: "Nariz de payaso",
    art: `<circle cx="100" cy="110" r="9.5" fill="#E5484D"/><circle cx="96.6" cy="106.6" r="2.8" fill="#fff" fill-opacity=".6"/>`,
  },
  {
    id: "pipe",
    slot: "face",
    label: "Pipa",
    art: `<path d="M110 127q10 4 18 4" stroke="#3B2A20" stroke-width="3.4" stroke-linecap="round"/><path fill="#7A4A2A" d="M126 123h15v9a7.5 7.5 0 0 1-15 0z"/><ellipse cx="133.5" cy="123" rx="7.5" ry="2.2" fill="#3B2A20"/><path d="M134 117c-3-4 3-6 0-10M139 115c-2-3 2-5 0-8" stroke="#C5CAD3" stroke-width="1.6" stroke-linecap="round"/>`,
  },
  // ---------------------------------------------------------------- neck
  {
    id: "scarf",
    slot: "neck",
    label: "Bufanda",
    art: `<path class="acc-fill" d="M110 150l13 42-13 3-9-40z"/><path d="M112 182l11-3M114 188l10-3" stroke="#fff" stroke-opacity=".45" stroke-width="2"/><path class="acc-fill" d="M64 141q36 17 72 0l3 13q-39 19-78 0z"/><path d="M66 147q34 15 68 0" stroke="#fff" stroke-opacity=".4" stroke-width="2"/>`,
  },
  {
    id: "bowtie",
    slot: "neck",
    label: "Pajarita",
    art: `<path class="acc-fill" d="M100 158 83 148v20zM100 158l17-10v20z"/><path d="M88 152l7 6-7 6M112 152l-7 6 7 6" stroke="#000" stroke-opacity=".22" stroke-width="1.4" stroke-linecap="round"/><rect class="acc-fill" x="95" y="153" width="10" height="10" rx="2.6"/><rect x="95" y="153" width="10" height="10" rx="2.6" fill="#000" fill-opacity=".18"/>`,
  },
  {
    id: "pearls",
    slot: "neck",
    label: "Collar de perlas",
    art: `<g fill="#F7F3EC" stroke="#D9CFC0" stroke-width=".9">${pearls}</g>`,
  },
  {
    id: "medal",
    slot: "neck",
    label: "Medalla",
    art: `<path class="acc-fill" d="M85 146l10 30h10l10-30h-9l-6 19-6-19z"/><circle cx="100" cy="185" r="10" fill="#F2C14E" stroke="#C9952A" stroke-width="1.6"/><path fill="#C9952A" d="M100 179l1.8 3.8 4.2.5-3.1 2.9.8 4.1-3.7-2-3.7 2 .8-4.1-3.1-2.9 4.2-.5z"/>`,
  },
  {
    id: "bandana",
    slot: "neck",
    label: "Pañuelo",
    art: `<path class="acc-fill" d="M63 141q37 15 74 0l-4 11-33 31-33-31z"/><path d="M66 147q34 13 68 0" stroke="#000" stroke-opacity=".16" stroke-width="2"/><g fill="#fff" fill-opacity=".6"><circle cx="85" cy="158" r="2"/><circle cx="100" cy="164" r="2.2"/><circle cx="115" cy="158" r="2"/><circle cx="93" cy="170" r="1.5"/><circle cx="107" cy="170" r="1.5"/><circle cx="100" cy="176" r="1.3"/></g>`,
  },
  {
    id: "badge",
    slot: "neck",
    label: "Acreditación",
    art: `<path class="acc-line" d="M82 145l12 33M118 145l-12 33" stroke-width="3" stroke-linecap="round"/><rect x="87" y="177" width="26" height="33" rx="3" fill="#FBFAF7" stroke="#C9CDD4" stroke-width="1.2"/><path class="acc-fill" d="M90 177h20a3 3 0 0 1 3 3v5H87v-5a3 3 0 0 1 3-3z"/><circle cx="100" cy="193" r="4.6" fill="#D9C2A6"/><path d="M93 203h14" stroke="#9AA0AA" stroke-width="1.8" stroke-linecap="round"/>`,
  },
  // ---------------------------------------------------------------- hand (right hand of the standing pose)
  {
    id: "mug",
    slot: "hand",
    label: "Taza",
    art: `<path d="M137 200h5a7 7 0 0 1 0 14h-5" stroke="#E9E2D6" stroke-width="3"/><rect x="109" y="193" width="29" height="31" rx="5" fill="#F7F3EC" stroke="#CDBFAE" stroke-width="1.3"/><rect class="acc-fill" x="109" y="205" width="29" height="6.5"/><ellipse cx="123.5" cy="194.6" rx="12.2" ry="3.3" fill="#6B4630"/>`,
  },
  {
    id: "wand",
    slot: "hand",
    label: "Varita",
    art: `<path d="M141 222 124 183" stroke="#2E2A26" stroke-width="3.4" stroke-linecap="round"/><path d="M125.8 187 124 183" stroke="#FBFAF7" stroke-width="3.6" stroke-linecap="round"/><path fill="#FFE27A" stroke="#E2A72E" stroke-width="1" stroke-linejoin="round" d="M123 167l2.6 5.4 6 .8-4.4 4.2 1 5.9-5.2-2.8-5.3 2.8 1-5.9-4.3-4.2 6-.8z"/><circle cx="114" cy="168" r="1.4" fill="#FFE27A"/><circle cx="133" cy="163" r="1.2" fill="#FFE27A"/>`,
  },
  {
    id: "wrench",
    slot: "hand",
    label: "Llave inglesa",
    art: `<path d="M141 221 129 192" stroke="#9AA0AA" stroke-width="6.5" stroke-linecap="round"/><path d="M121 179a9 9 0 1 0 13-1" stroke="#9AA0AA" stroke-width="6.5" stroke-linecap="round"/><path d="M139 214l-8-19" stroke="#fff" stroke-opacity=".35" stroke-width="1.6" stroke-linecap="round"/>`,
  },
  {
    id: "magnifier",
    slot: "hand",
    label: "Lupa",
    art: `<path d="M141 221 131 195" stroke="#6B4630" stroke-width="5" stroke-linecap="round"/><circle cx="125" cy="181" r="12" fill="#BFE0FF" fill-opacity=".3" stroke="#9AA0AA" stroke-width="3.4"/><path d="M118 175q4-4 9-3" stroke="#fff" stroke-opacity=".7" stroke-width="2" stroke-linecap="round"/>`,
  },
  {
    id: "rose",
    slot: "hand",
    label: "Rosa",
    art: `<path d="M141 221Q134 203 127 191" stroke="#3F7D3A" stroke-width="2.6" stroke-linecap="round"/><path fill="#3F7D3A" d="M134 205c-6-3-10-1-12 3 6 2 10 1 12-3z"/><circle cx="126" cy="185" r="7.5" fill="#D6334A"/><path d="M122 184q4-5 8 0q-4 4-8 0zM123 189q3 2 6-1" stroke="#9E1F33" stroke-width="1.2" stroke-linecap="round"/>`,
  },
  {
    id: "balloon",
    slot: "hand",
    label: "Globo",
    art: `<path d="M140 213q14-30 34-57" stroke="#8A8F98" stroke-width="1.2"/><ellipse class="acc-fill" cx="176" cy="138" rx="14" ry="17"/><path class="acc-fill" d="M173 156l3-3 3 3z"/><path d="M169 130q2-6 7-7" stroke="#fff" stroke-opacity=".6" stroke-width="2.4" stroke-linecap="round"/>`,
  },
  // ---------------------------------------------------------------- back (behind the body; ends at 210, the bottom of the shortest pose)
  {
    id: "cape",
    slot: "back",
    label: "Capa",
    art: `<path class="acc-fill" d="M64 146h72q34 32 50 64H14q16-32 50-64z"/><path d="M64 146h72q34 32 50 64H14q16-32 50-64z" fill="#000" fill-opacity=".22"/><path d="M28 202q10-22 26-40M172 202q-10-22-26-40" stroke="#000" stroke-opacity=".14" stroke-width="2" stroke-linecap="round"/>`,
  },
  {
    id: "jetpack",
    slot: "back",
    label: "Mochila cohete",
    art: `<path fill="#F5B83D" d="M37 192h11l-5.5 14zM152 192h11l-5.5 14z"/><path fill="#FFE27A" d="M39.5 192h6l-3 8zM154.5 192h6l-3 8z"/><path fill="#5A616D" d="M34 186h17l-2 6H36zM149 186h17l-2 6h-13z"/><rect class="acc-fill" x="31" y="134" width="23" height="54" rx="10"/><rect class="acc-fill" x="146" y="134" width="23" height="54" rx="10"/><path d="M36 142v36M151 142v36" stroke="#fff" stroke-opacity=".35" stroke-width="3" stroke-linecap="round"/><path d="M31 150h23M146 150h23" stroke="#000" stroke-opacity=".18" stroke-width="2"/>`,
  },
  {
    id: "wings",
    slot: "back",
    label: "Alas",
    art: `${wing}<g transform="matrix(-1 0 0 1 200 0)">${wing}</g>`,
  },
  {
    id: "guitar",
    slot: "back",
    label: "Guitarra",
    // Slung across his back with the body out at his left hip (the viewer's right) and the headstock over the other
    // shoulder: centred on him, the body was hidden behind the torso and only a bare neck showed.
    art: `<g transform="translate(58 4) rotate(-68 100 182)"><rect x="96" y="58" width="8" height="104" fill="#6B4630"/><path d="M97 62v98M100 62v98M103 62v98" stroke="#E9E2D6" stroke-opacity=".7" stroke-width=".6"/><rect x="92.5" y="44" width="15" height="17" rx="2.5" fill="#3B2A20"/><path d="M92.5 48h-3M92.5 55h-3M107.5 48h3M107.5 55h3" stroke="#C9CDD4" stroke-width="2" stroke-linecap="round"/><ellipse class="acc-fill" cx="100" cy="160" rx="17" ry="15"/><ellipse class="acc-fill" cx="100" cy="182" rx="24" ry="19"/><path d="M84 160q16-9 32 0M78 186q22 14 44 0" stroke="#000" stroke-opacity=".16" stroke-width="2" fill="none"/><circle cx="100" cy="168" r="5.5" fill="#2E2A26"/><rect x="91" y="186" width="18" height="4" rx="1.5" fill="#3B2A20"/></g>`,
  },
] as const;

export type GibAccessory = (typeof GIB_ITEMS)[number]["id"];
export const GIB_ACCESSORIES: readonly GibAccessory[] = GIB_ITEMS.map((item) => item.id);
export const GIB_ACCESSORY_LABEL = Object.fromEntries(GIB_ITEMS.map((item) => [item.id, item.label])) as Record<GibAccessory, string>;

const BY_ID = new Map<string, (typeof GIB_ITEMS)[number]>(GIB_ITEMS.map((item) => [item.id, item]));

export function isGibAccessory(value: unknown): value is GibAccessory {
  return typeof value === "string" && BY_ID.has(value);
}
/** The slot an accessory goes in. */
export function gibSlotOf(id: GibAccessory): GibSlot {
  return BY_ID.get(id)!.slot;
}
/** The drawing of an accessory (SVG elements in Gib's coordinates). */
export function gibAccessoryArt(id: GibAccessory): string {
  return BY_ID.get(id)?.art ?? "";
}
/** A slot's accessories, in the order the settings offer them. */
export function gibSlotItems(slot: GibSlot): GibAccessory[] {
  return GIB_ITEMS.filter((item) => item.slot === slot).map((item) => item.id);
}

// ---------------------------------------------------------------- outfits

/** What the user picks for a slot: an accessory, nothing, or whatever the theme brings (Settings › Apariencia › Gib). */
export type GibChoice = GibAccessory | "none" | "theme";
export type GibOutfit = Record<GibSlot, GibChoice>;
/** What a theme puts on Gib: per slot an accessory or explicitly nothing; a slot left out keeps its base theme's. */
export type GibThemeOutfit = Partial<Record<GibSlot, GibAccessory | "none">>;

export const DEFAULT_GIB_OUTFIT: GibOutfit = { head: "theme", eyes: "theme", face: "theme", neck: "theme", hand: "theme", back: "theme" };

/**
 * The old single list of accessories (settings and theme files up to v2.8) as one item per slot: the first one of
 * each slot in the list wins (two hats could be chosen at once then).
 */
export function outfitFromList(list: readonly unknown[]): Partial<Record<GibSlot, GibAccessory>> {
  const out: Partial<Record<GibSlot, GibAccessory>> = {};
  for (const name of list) {
    if (!isGibAccessory(name)) continue;
    const slot = gibSlotOf(name);
    if (!out[slot]) out[slot] = name;
  }
  return out;
}

/** A valid choice for that slot: one of its accessories, "none" or "theme" (anything else: "theme"). */
function choiceFor(slot: GibSlot, value: unknown): GibChoice {
  if (value === "none" || value === "theme") return value;
  return isGibAccessory(value) && gibSlotOf(value) === slot ? value : "theme";
}

/**
 * The user's outfit from what was stored: the per-slot `outfit`, or the old `accessories` list (the slots it named take
 * those items; the rest keep following the theme, as the theme's accessories were added to the user's before).
 */
export function normalizeGibOutfit(outfit: unknown, legacyList?: unknown): GibOutfit {
  if (outfit && typeof outfit === "object" && !Array.isArray(outfit)) {
    const raw = outfit as Record<string, unknown>;
    return Object.fromEntries(GIB_SLOTS.map((slot) => [slot, choiceFor(slot, raw[slot])])) as GibOutfit;
  }
  if (Array.isArray(legacyList)) return { ...DEFAULT_GIB_OUTFIT, ...outfitFromList(legacyList) };
  return { ...DEFAULT_GIB_OUTFIT };
}

/**
 * A theme's Gib field from settings or a theme file: the per-slot object, or the old list. An old list replaced
 * the base theme's whole set, so the slots it does not name become explicitly empty. Unknown values are dropped.
 */
export function sanitizeThemeOutfit(value: unknown): GibThemeOutfit | undefined {
  if (Array.isArray(value)) {
    const items = outfitFromList(value);
    return Object.fromEntries(GIB_SLOTS.map((slot) => [slot, items[slot] ?? "none"])) as GibThemeOutfit;
  }
  if (!value || typeof value !== "object") return undefined;
  const raw = value as Record<string, unknown>;
  const out: GibThemeOutfit = {};
  for (const slot of GIB_SLOTS) {
    const item = raw[slot];
    if (item === "none" || (isGibAccessory(item) && gibSlotOf(item) === slot)) out[slot] = item;
  }
  return out;
}

/** Whether a theme file's Gib field is something a theme can carry (an import refuses the file otherwise). */
export function themeOutfitValid(value: unknown): boolean {
  if (Array.isArray(value)) return value.every(isGibAccessory);
  if (!value || typeof value !== "object") return false;
  return Object.entries(value as Record<string, unknown>).every(
    ([slot, item]) => (GIB_SLOTS as readonly string[]).includes(slot) && (item === "none" || (isGibAccessory(item) && gibSlotOf(item) === slot)),
  );
}

/** A base theme's outfit with a custom theme's over it, slot by slot. */
export function mergeThemeOutfit(base: GibThemeOutfit | undefined, own: GibThemeOutfit | undefined): GibThemeOutfit {
  return { ...(base ?? {}), ...(own ?? {}) };
}

/** What Gib wears, one per slot in slot order: the user's choice, or the theme's where the user follows it. */
export function wornAccessories(outfit: GibOutfit | undefined, theme: GibThemeOutfit | undefined): GibAccessory[] {
  const worn: GibAccessory[] = [];
  for (const slot of GIB_SLOTS) {
    const choice = outfit?.[slot] ?? "theme";
    const item = choice === "theme" ? theme?.[slot] : choice;
    if (item && item !== "none" && isGibAccessory(item) && gibSlotOf(item) === slot) worn.push(item);
  }
  return worn;
}

/** The theme's accessory for a slot, or null (shown next to «Del tema» in the settings). */
export function themeItemFor(theme: GibThemeOutfit | undefined, slot: GibSlot): GibAccessory | null {
  const item = theme?.[slot];
  return item && item !== "none" ? item : null;
}
