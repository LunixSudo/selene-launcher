import type { LoaderVersion, PackFormat } from "#lib/api.ts";
import { isCommonLoader } from "#lib/loaders.ts";

const device = /^(?:con|prn|aux|nul|conin\$|conout\$|(?:com|lpt)[1-9¹²³]) *(?:\.|$)/i;

export function canExportPack(loader: LoaderVersion | null) {
  return !loader || isCommonLoader(loader.loader);
}

export function packSaveOptions(title: string, format: PackFormat) {
  const clean = title.replace(/[\p{Cc}<>:"/\\|?*\s]+/gu, " ").replace(/^[. ]+/, "");
  const stem = [...clean]
    .slice(0, 100)
    .join("")
    .replace(/[. ]+$/, "");
  const name = !stem || device.test(stem) ? "Selene" : stem;
  const modrinth = format === "mrpack";
  const extension = modrinth ? "mrpack" : "zip";
  return {
    defaultPath: `${name}.${extension}`,
    filters: [{ name: modrinth ? "Modrinth" : "CurseForge", extensions: [extension] }],
  };
}
