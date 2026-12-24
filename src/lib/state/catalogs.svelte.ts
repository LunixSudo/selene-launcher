import { api, type Source } from "#lib/api.ts";

export const catalogs = $state({ curseforge: false });

export function catalogAvailable(source: Source) {
  return source === "modrinth" || (source === "curseforge" && catalogs.curseforge);
}

export async function loadCatalogs() {
  catalogs.curseforge = await api.hasCurseForge().catch(() => false);
}
