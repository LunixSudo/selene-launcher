import { open } from "@tauri-apps/plugin-dialog";
import { t } from "#lib/i18n/index.svelte.ts";
import { serverText as s, serverError } from "#lib/i18n/local-servers.ts";
import { local, type ServerArchive } from "#lib/local-servers.ts";
import { goto } from "$app/navigation";
import { isPackFile } from "./pack-imports.svelte.ts";
import { serverLibrary } from "./server-library.svelte.ts";
import { toast } from "./toasts.svelte.ts";

export const serverImports = $state({
  checking: false,
  pending: null as ServerArchive | null,
});

function problem(body: string) {
  toast({ kind: "error", title: s("importTitle"), body });
}

async function propose(archive: ServerArchive) {
  if (serverLibrary.installing || serverImports.pending || document.querySelector("dialog[open]")) {
    problem(t("serverErrors.busy"));
    return;
  }
  if (location.pathname !== "/servers" || location.search) await goto("/servers");
  if (location.pathname === "/servers" && !location.search) serverImports.pending = archive;
}

export async function chooseServerArchive() {
  if (serverImports.checking || serverLibrary.installing) return;
  serverImports.checking = true;
  try {
    const path = await open({ filters: [{ name: "ZIP", extensions: ["zip"] }] });
    if (!path) return;
    const archive = await local.inspectArchive(path);
    if (!archive) return problem(s("archiveFormat"));
    await propose(archive);
  } catch (error) {
    problem(serverError(error));
  } finally {
    serverImports.checking = false;
  }
}

export async function importArchives(
  paths: readonly string[],
  importPacks: (paths: string[]) => Promise<unknown>,
) {
  const files = [...new Set(paths.filter(isPackFile))];
  if (!files.length) return;
  if (serverImports.checking) return problem(t("serverErrors.busy"));
  serverImports.checking = true;
  try {
    for (const path of files) {
      if (!/\.zip$/i.test(path)) continue;
      const archive = await local.inspectArchive(path);
      if (!archive) continue;
      if (files.length > 1) return problem(s("singleArchive"));
      await propose(archive);
      return;
    }
  } catch (error) {
    problem(serverError(error));
    return;
  } finally {
    serverImports.checking = false;
  }
  await importPacks(files);
}
