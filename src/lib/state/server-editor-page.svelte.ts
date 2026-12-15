import { listen } from "@tauri-apps/api/event";
import { t } from "#lib/i18n/index.svelte.ts";
import { serverError } from "#lib/i18n/local-servers.ts";
import { type LocalServer, local, type Phase } from "#lib/local-servers.ts";

export function editorPage(getId: () => string) {
  let server = $state.raw<LocalServer>();
  let phase = $state<Phase>("starting");
  let error = $state("");
  let retry = $state(0);

  $effect(() => {
    const id = getId();
    void retry;
    let active = true;
    let phaseChanged = false;
    phase = "starting";
    server = undefined;
    error = "";
    if (!id) {
      error = t("workbench.invalidPath");
      return;
    }

    // Register before reading the snapshot so a concurrent server start keeps the editor read-only.
    const subscription = listen<{ id: string; phase: Phase }>(
      "server-phase-changed",
      ({ payload }) => {
        if (active && payload.id === id) {
          phaseChanged = true;
          phase = payload.phase;
        }
      },
    );
    async function load() {
      await subscription;
      if (!active) return;
      const [servers, state] = await Promise.all([
        local.list(),
        local.console(id, Number.MAX_SAFE_INTEGER),
      ]);
      if (!active) return;
      server = servers.find((row) => row.id === id);
      if (!server) throw new Error(t("workbench.invalidPath"));
      if (!phaseChanged) phase = state.phase;
    }
    void load().catch((err) => {
      if (active) error = serverError(err);
    });
    return () => {
      active = false;
      void subscription.then((stop) => stop()).catch(() => {});
    };
  });

  return {
    get server() {
      return server;
    },
    get running() {
      return phase !== "stopped" && phase !== "failed";
    },
    get error() {
      return error;
    },
    reload() {
      retry++;
    },
  };
}
