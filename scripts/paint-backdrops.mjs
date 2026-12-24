import { ACCENTS } from "../src/lib/accents.ts";
import {
  createScene,
  GALLERY_TIME,
  previewImage,
  SHADER_BACKDROPS,
  stillImage,
} from "../src/lib/backdrops.ts";
import css from "../src/lib/styles/global.css?inline";

const style = document.createElement("style");
style.textContent = css;
document.head.append(style);
document.documentElement.dataset.style = "solid";
const frames = {};

for (const kind of SHADER_BACKDROPS) {
  const canvas = document.createElement("canvas");
  document.body.append(canvas);
  const scene = createScene(canvas, kind);
  if (!scene) throw new Error(`WebGL could not render ${kind}`);

  function capture(path, accent, light, width, height) {
    canvas.width = width;
    canvas.height = height;
    scene.paint(GALLERY_TIME, { accent, hue: 0, light });
    frames[path] = canvas.toDataURL("image/webp", 0.91);
  }

  for (const theme of ["dark", "light"]) {
    document.documentElement.dataset.theme = theme;
    const light = theme === "light";
    capture(stillImage(kind, theme), ACCENTS.violet, light, 1120, 720);
    const variants = new Map();
    for (const [name, accent] of Object.entries(ACCENTS)) {
      variants.set(previewImage(kind, name, theme), accent);
    }
    for (const [path, accent] of variants) {
      capture(path, accent, light, 336, variants.size > 1 ? 207 : 216);
    }
  }
  scene.dispose();
  canvas.remove();
}

document.body.textContent = JSON.stringify(frames);
