import { readFileSync } from "node:fs";

const read = (file) => readFileSync(new URL(`../${file}`, import.meta.url), "utf8");
const { dependencies } = JSON.parse(read("package.json"));
const cli = JSON.parse(read("node_modules/@tauri-apps/cli/package.json"));
const template = read("src-tauri/nsis/installer.nsi");
if (template.split(/\r?\n/, 1)[0] !== `; @tauri-apps/cli ${cli.version}`) {
  console.error(
    `Review the NSIS template and both language files for Tauri CLI ${cli.version} (see CONTRIBUTING.md).`,
  );
  process.exitCode = 1;
}

const lock = read("Cargo.lock");
const crates = new Map(
  [...lock.matchAll(/^name = "(tauri(?:-plugin-[\w-]+)?)"\r?\nversion = "([^"]+)"/gm)].map(
    ([, name, version]) => [name, version],
  ),
);

// Tauri needs the same major and minor versions on both sides of the desktop build.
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
