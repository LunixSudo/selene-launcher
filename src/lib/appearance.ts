// Built-in covers and icons for instance cards. Each icon uses a 24×24 stroke path.

export const ICONS = {
  cube: "M12 2 21 7v10l-9 5-9-5V7zM3 7l9 5 9-5M12 12v10M3 11l3 1.7v2.6l3 1.6v-2.6l3 1.7 4-2.2V11l2.5-1.4",
  sword: "M8 13 17 4l4-1-1 5-9 8M5.5 11.5l7 7M4 13l2-2m5 9 2-2M8 16l-4.5 4.5M3 19l2 2",
  pickaxe: "M13 8 3 18l3 3L16 11M5 4c9-2 17 6 15 15l-4-6-5-5zM15 5l2-2 4 4-2 2",
  gem: "M3 9 7 4h10l4 5-9 12zM3 9h18M8 9l4 12 4-12-4-5z",
  tree: "M12 2 6 9h3l-5 6h4l-3 3h14l-3-3h4l-5-6h3zM12 18v4",
  flame:
    "M11 2c1 4-1 6-3 8L6 8c-3 5-2 13 6 13 7 0 10-8 5-14 0 2-1 3-2 4 1-4-1-7-4-9ZM9 20c-1-3 2-5 3-6 2 2 4 4 3 6",
  moon: "M20.5 14.5A9 9 0 0 1 9.5 3.5a8 8 0 0 0 11 11ZM17 2.5l.9 3.1L21 6.5l-3.1.9-.9 3.1-.9-3.1-3.1-.9 3.1-.9z",
  mountain: "M2 19 10 5l8 14zM14 12l2-3 6 10h-4M7 11l2 1 2-2 2 1M18 3v2m-1-1h2",
  star: "M12 2.5 15 9l7 .8-5.2 4.8 1.4 6.7L12 18l-6.2 3.3 1.4-6.7L2 9.8 9 9z",
  heart: "M3 7h3V4h4v3h4V4h4v3h3v6h-3v3h-3v3h-2v2h-2v-2H9v-3H6v-3H3zM7 9v2",
  shield: "M12 2 4 5v6c0 5 4 8 8 11 4-3 8-6 8-11V5zM4 9h16M12 9v12",
  rocket:
    "M7 12C9 6 14 3 21 3c0 7-3 12-9 14zM8 10H5l-3 4 5-1M14 16v3l-4 3 1-5M6 18l-3 3M17 9a2 2 0 1 1-4 0 2 2 0 1 1 4 0",
  castle: "M3 4h3v3h3V4h6v3h3V4h3v7l-2 2v8H5v-8l-2-2zM10 21v-4a2 2 0 0 1 4 0v4M9 10v1m6-1v1",
  potion: "M8 3h8v3H8zM10 6v4a6 6 0 1 0 4 0V6M6.5 15c4-3 7 3 11 0M18 8h3m-1.5-1.5v3",
  compass: "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0ZM16 8l-2.5 5.5L8 16l2.5-5.5zM10.5 10.5l3 3",
  bow: "M3 4c9 0 17 8 17 17L3 4ZM4 20 21 3m-5 0h5v5M4 16v4h4",
  axe: "M12 9 3 18l3 3 9-9M9 6l4-4 5 5 3-1c1 4-1 8-5 10l-2-5z",
  portal: "M4 21V3h16v18zM7.5 21V6.5h9V21M11 11h2m-1-1v2m1 4h.1",
};

type InstanceIcon = keyof typeof ICONS;
export const ICON_KEYS = Object.keys(ICONS) as InstanceIcon[];

/** Crop small tiles around the focus point. Extend the sky above the horizon. */
const SCENES: Record<string, { focus: [number, number]; sky: string }> = {
  moonlit: { focus: [50, 78], sky: "#7761d4" },
  plains: { focus: [30, 60], sky: "#5397ed" },
  nether: { focus: [50, 85], sky: "#c64639" },
  dusk: { focus: [30, 60], sky: "#f0834d" },
  island: { focus: [50, 55], sky: "#3673cb" },
  snowfall: { focus: [50, 70], sky: "#859fe0" },
};
const SCENE_KEYS = Object.keys(SCENES);

const GRADIENTS = {
  aurora: "linear-gradient(135deg, #3ad6c4, #5b7cff 55%, #a35bff)",
  sunset: "linear-gradient(135deg, #ff9a5b, #ff5b8a 55%, #8a5bff)",
  ocean: "linear-gradient(135deg, #22c1ee, #2a6bd8 60%, #1d3f9e)",
  forest: "linear-gradient(135deg, #a8e063, #3c9d5d 55%, #1f5f4a)",
  lava: "linear-gradient(135deg, #ffd25b, #ff7a3d 50%, #c4292b)",
  night: "linear-gradient(135deg, #3b3f8f, #1f2253 55%, #0d0f2b)",
  candy: "linear-gradient(135deg, #ffb3e6, #c39bff 55%, #8fd3ff)",
  stone: "linear-gradient(135deg, #b8bcc8, #7d8394 55%, #4b505e)",
};

/** CSS `background` values for all covers. */
export const COVERS: Record<string, string> = {
  ...Object.fromEntries(
    Object.entries(SCENES).map(
      ([
        key,
        {
          focus: [x, y],
        },
      ]) => [key, `url("/covers/${key}.png") ${x}% ${y}% / cover no-repeat`],
    ),
  ),
  ...GRADIENTS,
};

export const DEFAULT_ICON = "cube";

// If the player hasn't picked a cover, use the instance ID to pick the same scene every time.
function coverKey(id: string, cover: string | null): string {
  if (cover && Object.hasOwn(COVERS, cover)) return cover;
  return SCENE_KEYS[hash(id) % SCENE_KEYS.length] ?? "moonlit";
}

export function coverOf(id: string, cover: string | null): string {
  return COVERS[coverKey(id, cover)] ?? GRADIENTS.aurora;
}

export function sceneOf(id: string, cover: string | null) {
  const key = coverKey(id, cover);
  const scene = SCENES[key];
  return scene ? { src: `/covers/${key}.png`, ...scene } : null;
}

export function iconOf(icon: string | null): string {
  return icon && Object.hasOwn(ICONS, icon) ? ICONS[icon as InstanceIcon] : ICONS[DEFAULT_ICON];
}

function hash(text: string): number {
  let value = 0;
  for (const char of text) {
    value = (value * 31 + char.charCodeAt(0)) >>> 0;
  }
  return value;
}
