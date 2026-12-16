import { readFileSync } from "node:fs";

const read = (file) => readFileSync(new URL(`../${file}`, import.meta.url), "utf8");
const { dependencies } = JSON.parse(read("package.json"));
const lock = read("Cargo.lock");
const crates = new Map(
  [...lock.matchAll(/^name = "(tauri(?:-plugin-[\w-]+)?)"\r?\nversion = "([^"]+)"/gm)].map(
    ([, name, version]) => [name, version],
  ),
);

// Tauri's desktop build requires matching major and minor releases on both sides.
const release = (version) => version.split(".").slice(0, 2).join(".");
for (const name of Object.keys(dependencies)) {
  if (!name.startsWith("@tauri-apps/")) continue;
  const crate = name === "@tauri-apps/api" ? "tauri" : name.replace("@tauri-apps/", "tauri-");
  const rust = crates.get(crate);
  const { version } = JSON.parse(read(`node_modules/${name}/package.json`));
  if (!rust || release(version) !== release(rust)) {
    console.error(
      `${name} ${version} requires ${crate} ${release(version)}.x, found ${rust ?? "no entry"} in Cargo.lock`,
    );
    process.exitCode = 1;
  }
}
