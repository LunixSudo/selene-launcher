import { Effect, getCurrentWindow } from "@tauri-apps/api/window";
import { prefersReducedMotion } from "svelte/motion";
import { ACCENTS, type Accent } from "#lib/accents.ts";
import { type BackdropDesign, type LiveBackdrop, readDesigns } from "#lib/backdrops/designs.ts";
import { SHADER_BACKDROPS } from "#lib/backdrops.ts";

export type Theme = "system" | "light" | "dark";
export type Style = "glass" | "mica" | "solid";
export type Font = "rounded" | "pixel" | "system";
export type AfterLaunch = "keep" | "minimize" | "close";
export type SortOrder = "lastPlayed" | "name" | "playTime" | "created";
export type InstanceView = "grid" | "list";
export type Backdrop = "none" | LiveBackdrop;
/** An instance's own background: the launcher's, its cover, or any of the animated ones. */
export type InstanceBackdrop = "app" | "cover" | Exclude<Backdrop, "none">;
export type SkinAnimation = "idle" | "walk" | "run" | "fly" | "wave";

export const THEMES: Theme[] = ["system", "light", "dark"];
export const STYLES: Style[] = ["glass", "mica", "solid"];
export const FONTS: Font[] = ["rounded", "pixel", "system"];
export const AFTER_LAUNCH: AfterLaunch[] = ["keep", "minimize", "close"];
export const SORT_ORDERS: SortOrder[] = ["lastPlayed", "name", "playTime", "created"];
export const INSTANCE_VIEWS: InstanceView[] = ["grid", "list"];
export const BACKDROPS: Backdrop[] = ["none", ...SHADER_BACKDROPS];
export const INSTANCE_BACKDROPS: InstanceBackdrop[] = ["app", "cover", ...SHADER_BACKDROPS];
export const SKIN_ANIMATIONS: SkinAnimation[] = ["idle", "walk", "run", "fly", "wave"];

export { ACCENTS, type Accent };

const STORAGE_KEY = "settings";

interface Settings {
  theme: Theme;
  style: Style;
  accent: Accent;
  font: Font;
  afterLaunch: AfterLaunch;
  restoreAfterGame: boolean;
  sort: SortOrder;
  /** Instances as tiles or as a compact list. */
  instanceView: InstanceView;
  collapsedGroups: string[];
  notifications: boolean;
  checkUpdates: boolean;
  installPaperCompletions: boolean;
  discordStatus: boolean;
  /** An animated background behind the whole window. */
  backdrop: Backdrop;
  customBackdrops: BackdropDesign[];
  /** Page transitions, hover lifts and the glowing play button. */
  motion: boolean;
  instanceBackdrops: Record<string, InstanceBackdrop>;
  /** A soft click when a button is pressed. */
  clickSound: boolean;
  skinAnimation: SkinAnimation;
  /** Whether the first-start question about looks or speed was answered. */
  setupDone: boolean;
  /** Looks the user saved to switch between quickly. */
  presets: StylePreset[];
  /** Lists fade out at the edges where they scroll on. */
  scrollFade: boolean;
  /** The side menu stays open next to the page instead of sliding over it. */
  menuPinned: boolean;
  /** Instances shown in the side menu, in the order they were pinned. */
  pinned: string[];
}

/** Everything that makes up how the launcher looks. */
export type Look = Pick<
  Settings,
  "theme" | "style" | "accent" | "font" | "backdrop" | "motion" | "clickSound"
>;

export interface StylePreset {
  name: string;
  look: Look;
}

const DEFAULTS: Settings = {
  theme: "system",
  style: "solid",
  accent: "violet",
  font: "rounded",
  afterLaunch: "close",
  restoreAfterGame: true,
  sort: "lastPlayed",
  instanceView: "grid",
  collapsedGroups: [],
  notifications: true,
  checkUpdates: true,
  installPaperCompletions: true,
  discordStatus: true,
  backdrop: "none",
  customBackdrops: [],
  motion: false,
  instanceBackdrops: {},
  clickSound: false,
  skinAnimation: "walk",
  setupDone: false,
  presets: [],
  scrollFade: true,
  menuPinned: false,
  pinned: [],
};

/** The two looks offered on the first start and kept in the settings. Colours stay as set. */
export const FAST: Partial<Look> = {
  style: "solid",
  backdrop: "none",
  motion: false,
  clickSound: false,
};

export const BEAUTIFUL: Partial<Look> = {
  style: "mica",
  backdrop: "aurora",
  motion: true,
  clickSound: true,
};

export const settings = $state<Settings>(load());

function load(): Settings {
  if (typeof window === "undefined") return checked({});
  try {
    return checked(JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}"));
  } catch {
    return checked({});
  }
}

/** Takes settings saved elsewhere, such as in a settings file, keeping only valid values. */
export function replaceSettings(saved: unknown) {
  Object.assign(settings, checked(saved));
}

/** Every value checked against what it may be, with the default in place of anything else. */
function checked(value: unknown): Settings {
  const saved: Partial<Settings> =
    typeof value === "object" && value !== null ? (value as Partial<Settings>) : {};
  const oneOf = <T>(value: unknown, allowed: readonly T[], fallback: T): T =>
    allowed.includes(value as T) ? (value as T) : fallback;
  const customBackdrops = readDesigns(saved.customBackdrops);
  const ids = customBackdrops.map((design) => design.id);
  const backdrops = [...BACKDROPS, ...ids];
  const instanceBackdrops = new Set([...INSTANCE_BACKDROPS, ...ids]);
  const checkLook = (look: Partial<Look>): Look => ({
    theme: oneOf(look.theme, THEMES, DEFAULTS.theme),
    style: oneOf(look.style, STYLES, DEFAULTS.style),
    accent: oneOf(look.accent, Object.keys(ACCENTS) as Accent[], DEFAULTS.accent),
    font: oneOf(look.font, FONTS, DEFAULTS.font),
    backdrop: oneOf(look.backdrop, backdrops, DEFAULTS.backdrop),
    motion: oneOf(look.motion, [true, false], DEFAULTS.motion),
    clickSound: oneOf(look.clickSound, [true, false], DEFAULTS.clickSound),
  });
  return {
    ...checkLook(saved),
    customBackdrops,
    afterLaunch: oneOf(saved.afterLaunch, AFTER_LAUNCH, DEFAULTS.afterLaunch),
    restoreAfterGame: oneOf(saved.restoreAfterGame, [true, false], DEFAULTS.restoreAfterGame),
    sort: oneOf(saved.sort, SORT_ORDERS, DEFAULTS.sort),
    instanceView: oneOf(saved.instanceView, INSTANCE_VIEWS, DEFAULTS.instanceView),
    collapsedGroups: Array.isArray(saved.collapsedGroups)
      ? saved.collapsedGroups.filter((group) => typeof group === "string")
      : DEFAULTS.collapsedGroups,
    notifications: oneOf(saved.notifications, [true, false], DEFAULTS.notifications),
    checkUpdates: oneOf(saved.checkUpdates, [true, false], DEFAULTS.checkUpdates),
    installPaperCompletions: oneOf(
      saved.installPaperCompletions,
      [true, false],
      DEFAULTS.installPaperCompletions,
    ),
    discordStatus: oneOf(saved.discordStatus, [true, false], DEFAULTS.discordStatus),
    instanceBackdrops: Object.fromEntries(
      Object.entries(saved.instanceBackdrops ?? {}).filter(([, backdrop]) =>
        instanceBackdrops.has(backdrop),
      ),
    ),
    skinAnimation: oneOf(saved.skinAnimation, SKIN_ANIMATIONS, DEFAULTS.skinAnimation),
    setupDone: oneOf(saved.setupDone, [true, false], DEFAULTS.setupDone),
    presets: Array.isArray(saved.presets)
      ? saved.presets
          .filter((preset) => typeof preset?.name === "string" && preset.look)
          .map((preset) => ({ name: preset.name, look: checkLook(preset.look) }))
      : DEFAULTS.presets,
    scrollFade: oneOf(saved.scrollFade, [true, false], DEFAULTS.scrollFade),
    menuPinned: oneOf(saved.menuPinned, [true, false], DEFAULTS.menuPinned),
    pinned: Array.isArray(saved.pinned)
      ? saved.pinned.filter((id) => typeof id === "string")
      : DEFAULTS.pinned,
  };
}

export function currentLook(from: Look = settings): Look {
  const { theme, style, accent, font, backdrop, motion, clickSound } = from;
  return { theme, style, accent, font, backdrop, motion, clickSound };
}

/** Whether the settings already look the way `look` describes. */
export function matchesLook(look: Partial<Look>): boolean {
  return Object.entries(look).every(([key, value]) => settings[key as keyof Look] === value);
}

const applied: { theme?: Settings["theme"]; style?: Style } = {};
let windowTheme = $state<Exclude<Theme, "system"> | null>(null);

export async function listenToWindowTheme() {
  const appWindow = getCurrentWindow();
  let changed = false;
  const unlisten = await appWindow
    .onThemeChanged(({ payload }) => {
      changed = true;
      windowTheme = payload;
    })
    .catch(() => undefined);
  // WebView2 can report a light CSS scheme while the native window follows dark Windows.
  const initialTheme = await appWindow.theme().catch(() => null);
  if (!changed) windowTheme = initialTheme;
  return unlisten;
}

export function motionEnabled(): boolean {
  return settings.motion && !prefersReducedMotion.current;
}

export function currentTheme(): Theme {
  return settings.theme === "system" ? (windowTheme ?? "system") : settings.theme;
}

// Call from an effect so it reruns whenever a setting changes.
export function applySettings(appearanceOnly = false) {
  const root = document.documentElement;
  const theme = currentTheme();
  if (root.dataset.theme !== theme) root.dataset.theme = theme;
  if (root.dataset.style !== settings.style) root.dataset.style = settings.style;
  root.dataset.font = settings.font;
  root.dataset.motion = motionEnabled() ? "on" : "off";
  root.style.setProperty("--accent", ACCENTS[settings.accent]);

  if (appearanceOnly) return;

  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(settings));
  } catch {
    // Not remembering the choice is fine.
  }

  // Windows redraws the whole window for each of these calls, and a burst of them leaves the
  // page drawn small in a corner, so they go out only when the value changed.
  const appWindow = getCurrentWindow();
  if (applied.theme !== settings.theme) {
    applied.theme = settings.theme;
    void appWindow.setTheme(settings.theme === "system" ? null : settings.theme).catch(() => {});
  }
  if (applied.style !== settings.style) {
    applied.style = settings.style;
    const effect = { glass: Effect.Acrylic, mica: Effect.Mica, solid: null }[settings.style];
    void (effect ? appWindow.setEffects({ effects: [effect] }) : appWindow.clearEffects()).catch(
      () => {},
    );
  }
}

export function togglePinned(id: string) {
  settings.pinned = settings.pinned.includes(id)
    ? settings.pinned.filter((pinned) => pinned !== id)
    : [...settings.pinned, id];
}

export function instanceBackdrop(id: string): InstanceBackdrop {
  const choice = settings.instanceBackdrops[id];
  return typeof choice === "string" ? choice : "app";
}
