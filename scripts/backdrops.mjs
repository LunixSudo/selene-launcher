import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { build } from "vite";

const browser = process.argv[2];
if (!browser) throw new Error("Run pnpm backdrops with the path to Chrome or Edge.");

async function render(directory) {
  await build({
    configFile: false,
    publicDir: false,
    build: {
      outDir: directory,
      emptyOutDir: false,
      lib: {
        entry: "scripts/paint-backdrops.mjs",
        formats: ["iife"],
        name: "Backdrops",
        fileName: () => "paint.js",
      },
    },
  });
  const html = join(directory, "index.html");
  writeFileSync(html, '<!doctype html><body><script src="paint.js"></script>');
  const page = execFileSync(
    browser,
    [
      "--headless",
      "--no-first-run",
      "--disable-extensions",
      "--disable-background-networking",
      "--disable-sync",
      `--user-data-dir=${join(directory, "profile")}`,
      "--dump-dom",
      pathToFileURL(html).href,
    ],
    { encoding: "utf8", windowsHide: true, timeout: 60000, maxBuffer: 16 * 1024 * 1024 },
  );
  const json = page.match(/<body>(\{[^<]+\})<\/body>/)?.[1];
  if (!json) throw new Error("No frames returned. Check WebGL support in the selected browser.");
  return Object.entries(JSON.parse(json)).map(([path, data]) => {
    const webp = /^data:image\/webp;base64,([A-Za-z0-9+/]+=*)$/.exec(data)?.[1];
    if (!webp || !/^\/backdrops\/(?:previews\/(?:[a-z]+\/)?)?[a-z-]+\.webp$/.test(path)) {
      throw new Error(`Unexpected frame for ${path}`);
    }
    return [resolve(`static${path}`), Buffer.from(webp, "base64")];
  });
}

const parent = realpathSync(tmpdir());
const folder = mkdtempSync(join(parent, "selene-backdrops-"));
try {
  const frames = await render(folder);
  for (const [file, contents] of frames) {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, contents);
  }
  console.log(`Rendered ${frames.length} backdrops and previews.`);
} finally {
  if (dirname(realpathSync(folder)) === parent) {
    rmSync(folder, { recursive: true, maxRetries: 5 });
  }
}
