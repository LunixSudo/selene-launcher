import { untrack } from "svelte";
import { api, type LauncherUpdate } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { saveBeforeExit } from "./exit.ts";

let checking = $state.raw<Promise<void>>();
let failure = $state.raw<(() => string) | null>(null);

export const launcherUpdate = $state({
  available: null as LauncherUpdate | null,
  checked: false,
  open: false,
  installing: false,
  get checking() {
    return checking !== undefined;
  },
  get error() {
    return failure?.() ?? null;
  },
});

export function updateLabel(offer: LauncherUpdate) {
  if (launcherUpdate.installing) return t("update.installing");
  return t(offer.portable ? "update.portable" : "update.available", { version: offer.version });
}

export function checkForUpdate(): Promise<void> {
  return untrack(() => {
    if (launcherUpdate.installing) return Promise.resolve();
    checking ??= fetchUpdate().finally(() => {
      checking = undefined;
    });
    return checking;
  });
}

async function fetchUpdate() {
  failure = null;
  launcherUpdate.checked = false;
  try {
    launcherUpdate.available = await api.checkUpdate();
    if (!launcherUpdate.available) launcherUpdate.open = false;
    launcherUpdate.checked = true;
  } catch (error) {
    failure = () => describeError(error);
  }
}

export async function installUpdate() {
  const offer = launcherUpdate.available;
  if (!offer || checking || launcherUpdate.installing) return;
  launcherUpdate.installing = true;
  failure = null;
  try {
    if (!offer.portable) {
      const issue = await saveBeforeExit();
      if (issue) {
        failure = () => issue.body;
        return;
      }
    }
    launcherUpdate.available = await api.installUpdate(offer.version);
    if (!launcherUpdate.available || launcherUpdate.available.version === offer.version) {
      launcherUpdate.open = false;
    }
  } catch (error) {
    failure = () => describeError(error);
  } finally {
    launcherUpdate.installing = false;
  }
}
