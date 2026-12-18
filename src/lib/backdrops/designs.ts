import { isShader, type ShaderBackdrop } from "../backdrops.ts";

export type DesignId = `custom-${number}`;
export type LiveBackdrop = ShaderBackdrop | DesignId;

export interface BackdropDesign {
  id: DesignId;
  name: string;
  shader: ShaderBackdrop;
  hue: number;
  speed: number;
  mirror: boolean;
}

export const NAME_LENGTH = 32;
export const MIN_SPEED = 25;
export const MAX_SPEED = 200;

export function createDesign(
  saved: BackdropDesign[],
  source: ShaderBackdrop | BackdropDesign,
): BackdropDesign {
  const ids = new Set(saved.map((design) => design.id));
  let next = saved.length + 1;
  while (ids.has(`custom-${next}`)) next++;
  const parameters =
    typeof source === "string" ? { shader: source, hue: 0, speed: 100, mirror: false } : source;
  return { ...parameters, id: `custom-${next}`, name: "" };
}

function isDesignId(value: unknown): value is DesignId {
  return typeof value === "string" && /^custom-[1-9]\d{0,8}$/.test(value);
}

function inRange(value: unknown, min: number, max: number): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= min && value <= max;
}

// Keep imported designs as a list of parameters for built-in scenes only.
export function readDesigns(value: unknown): BackdropDesign[] {
  if (!Array.isArray(value)) return [];
  const designs: BackdropDesign[] = [];
  const ids = new Set<DesignId>();
  for (const entry of value) {
    if (!entry || typeof entry !== "object") continue;
    const { id, name, shader, hue, speed, mirror } = entry;
    if (!isDesignId(id) || ids.has(id)) continue;
    if (typeof name !== "string" || !name.trim() || name.length > NAME_LENGTH) continue;
    if (typeof shader !== "string" || !isShader(shader)) continue;
    if (!inRange(hue, -180, 180) || !inRange(speed, MIN_SPEED, MAX_SPEED)) continue;
    if (typeof mirror !== "boolean") continue;
    ids.add(id);
    designs.push({ id, name: name.trim(), shader, hue, speed, mirror });
  }
  return designs;
}
