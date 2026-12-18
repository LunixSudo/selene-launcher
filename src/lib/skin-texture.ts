type Paint = (image: HTMLImageElement) => void;

const LIMIT = 24;
const textures = new Map<string, Promise<HTMLImageElement>>();
const awaitingRetry = new Map<string, Set<Paint>>();

/** Load the local 3D module on intent. Only the skins page creates a WebGL context. */
export function preloadSkinViewer() {
  void import("./skin-renderer.ts").catch(() => {});
}

/** Portraits, cape swatches and the 3D preview use the same Minecraft textures. */
function loadTexture(url: string): Promise<HTMLImageElement> {
  const cached = textures.get(url);
  if (cached) {
    textures.delete(url);
    textures.set(url, cached);
    return cached;
  }
  const image = new Image();
  image.crossOrigin = "anonymous";
  image.src = url;
  const loading = image.decode().then(() => image);
  textures.set(url, loading);
  if (textures.size > LIMIT) {
    const oldest = textures.keys().next();
    if (!oldest.done) textures.delete(oldest.value);
  }
  void loading.then(
    () => {
      const waiting = awaitingRetry.get(url);
      if (!waiting) return;
      awaitingRetry.delete(url);
      for (const paint of waiting) paint(image);
    },
    () => {
      if (textures.get(url) === loading) textures.delete(url);
    },
  );
  return loading;
}

/** A successful retry in one view also repairs the other views of the same texture. */
export function watchTexture(url: string, draw: Paint, failed?: () => void) {
  let active = true;
  const paint: Paint = (image) => {
    if (!active) return;
    try {
      draw(image);
    } catch {
      failed?.();
    }
  };
  void loadTexture(url).then(paint, () => {
    if (!active) return;
    let waiting = awaitingRetry.get(url);
    if (!waiting) {
      waiting = new Set();
      awaitingRetry.set(url, waiting);
    }
    waiting.add(paint);
    failed?.();
  });
  return () => {
    active = false;
    const waiting = awaitingRetry.get(url);
    if (waiting?.delete(paint) && !waiting.size) awaitingRetry.delete(url);
  };
}
