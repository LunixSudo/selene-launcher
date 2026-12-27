import type { Attachment } from "svelte/attachments";

const CACHE = "selene-addon-icons-v1";
const DAY = 24 * 60 * 60 * 1000;
const LIMIT = 512;
const SIZE = 80;
const RECENT_LIMIT = 96;

let storage: Promise<Cache | undefined> | undefined;
let trimTimer: number | undefined;

interface Thumbnail {
  src: string;
  savedAt: number;
}

// Keep the first screen of thumbnails ready when the player goes back to a recent folder.
const recent = new Map<string, Thumbnail | null>();
const restoring = new Map<string, Promise<Thumbnail | undefined>>();
const refreshing = new Map<string, Promise<Thumbnail | undefined>>();

function remember(url: string, icon: Thumbnail | null) {
  recent.delete(url);
  recent.set(url, icon);
  if (recent.size <= RECENT_LIMIT) return;
  const oldest = recent.keys().next();
  if (!oldest.done) recent.delete(oldest.value);
}

function fresh(icon: Thumbnail) {
  const age = Date.now() - icon.savedAt;
  return age >= 0 && age < DAY;
}

async function openCache() {
  try {
    return await globalThis.caches?.open(CACHE);
  } catch {
    return undefined;
  }
}

async function trim(cache: Cache) {
  const keys = await cache.keys();
  for (const key of keys.slice(0, Math.max(0, keys.length - LIMIT))) {
    await cache.delete(key);
  }
}

// Save only a small thumbnail encoded locally. Never keep the full image response.
async function save(cache: Cache, url: string, icon: Thumbnail) {
  const response = new Response(icon.src, { headers: { "X-Saved": String(icon.savedAt) } });
  await cache.put(url, response);
  window.clearTimeout(trimTimer);
  trimTimer = window.setTimeout(() => void trim(cache).catch(() => {}), 1000);
}

async function read(cache: Cache, url: string) {
  const response = await cache.match(url);
  if (!response) return;
  const src = await response.text();
  if (!/^data:image\/(webp|png);base64,/.test(src)) return;
  return { src, savedAt: Number(response.headers.get("X-Saved")) };
}

/** Folder previews can read local thumbnails. Only fetch missing ones for visible rows. */
export async function restoreAddonIcon(url: string) {
  if (!url.startsWith("https://")) return;
  const known = recent.get(url);
  if (known !== undefined) return known ?? undefined;
  const pending = restoring.get(url);
  if (pending) return pending;

  storage ??= openCache();
  const task = storage.then((cache) => cache && read(cache, url)).catch(() => undefined);
  restoring.set(url, task);
  try {
    const icon = await task;
    // A cache miss can still trigger a download after we check the file list.
    remember(url, icon ?? null);
    return icon;
  } finally {
    restoring.delete(url);
  }
}

async function download(url: string, cache: Cache) {
  const image = new Image();
  image.crossOrigin = "anonymous";
  image.referrerPolicy = "no-referrer";
  image.src = url;
  await image.decode();
  const src = thumbnail(image);
  if (!src) return;
  const icon = { src, savedAt: Date.now() };
  remember(url, icon);
  // Show the thumbnail even if the disk cache is full or slow to write.
  void save(cache, url, icon).catch(() => {});
  return icon;
}

function refresh(url: string, cache: Cache) {
  const pending = refreshing.get(url);
  if (pending) return pending;
  const task = download(url, cache)
    .catch(() => undefined)
    .finally(() => refreshing.delete(url));
  refreshing.set(url, task);
  return task;
}

function thumbnail(image: HTMLImageElement) {
  const canvas = document.createElement("canvas");
  canvas.width = SIZE;
  canvas.height = SIZE;
  const ctx = canvas.getContext("2d");
  if (!ctx) return;
  const scale = SIZE / Math.min(image.naturalWidth, image.naturalHeight);
  const w = image.naturalWidth * scale;
  const h = image.naturalHeight * scale;
  ctx.drawImage(image, (SIZE - w) / 2, (SIZE - h) / 2, w, h);
  return canvas.toDataURL("image/webp", 0.9);
}

const pending = new WeakMap<Element, () => void>();
let observer: IntersectionObserver | undefined;

function visible(entries: IntersectionObserverEntry[]) {
  for (const { isIntersecting, target } of entries) {
    if (!isIntersecting) continue;
    observer?.unobserve(target);
    pending.get(target)?.();
    pending.delete(target);
  }
}

export function addonIcon(url: string, online: boolean): Attachment<HTMLImageElement> {
  return (node) => {
    if (!url.startsWith("https://")) {
      node.hidden = true;
      return;
    }

    function display(icon: Thumbnail) {
      node.hidden = false;
      if (node.getAttribute("src") !== icon.src) node.src = icon.src;
    }

    const known = recent.get(url);
    if (known) {
      remember(url, known);
      display(known);
      if (!online || fresh(known)) return;
    }

    let active = true;
    async function show() {
      const saved = await restoreAddonIcon(url);
      if (!active) return;
      if (saved) display(saved);
      if (!online || (saved && fresh(saved))) return;

      const cache = await storage;
      if (!active) return;
      const icon = cache && (await refresh(url, cache));
      if (!active) return;
      if (icon) {
        display(icon);
      } else if (!saved) {
        // Some hosts let the browser show an image but block reading its pixels from a canvas.
        node.hidden = false;
        node.src = url;
      }
    }
    observer ??= new IntersectionObserver(visible, { rootMargin: "160px" });
    pending.set(
      node,
      () =>
        void show().catch(() => {
          if (active && !node.hasAttribute("src")) node.hidden = true;
        }),
    );
    observer.observe(node);
    return () => {
      active = false;
      pending.delete(node);
      observer?.unobserve(node);
    };
  };
}
