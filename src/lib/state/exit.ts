import { api } from "#lib/api.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { launcherSettings } from "./launcher-settings.svelte.ts";
import { finishServerEdits } from "./server-editor.svelte.ts";

export async function saveBeforeExit() {
  try {
    const [issue] = await Promise.all([launcherSettings.finishSave(), finishServerEdits()]);
    if (issue) return { title: t("settings.title"), body: issue };
  } catch {
    return { title: t("workbench.editorTitle"), body: t("workbench.draftError") };
  }
  return undefined;
}

export async function uninstallLauncher() {
  const issue = await saveBeforeExit();
  if (issue) return issue.body;
  await api.uninstallLauncher();
  return undefined;
}
