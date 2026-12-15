const textures = new Map<string, Promise<HTMLImageElement>>();
const LIMIT = 24;

/** Portraits, cape swatches and the 3D preview use the same Minecraft textures. */
export function loadTexture(url: string): Promise<HTMLImageElement> {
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
  void loading.catch(() => {
    if (textures.get(url) === loading) textures.delete(url);
  });
  return loading;
}
