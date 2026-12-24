import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { api, type CrashReport, type GameExited, type GameLog } from "#lib/api.ts";
import { instanceHref } from "#lib/history.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { notify } from "#lib/notify.ts";
import { goto } from "$app/navigation";
import {
  instanceName,
  library,
  play,
  prepareAll,
  refreshInstances,
  registerImport,
  reportContent,
  reportLaunch,
} from "./instances.svelte.ts";
import { settings } from "./settings.svelte.ts";

const logListeners = new Set<(log: GameLog) => void>();

export function onGameLog(listener: (log: GameLog) => void) {
  logListeners.add(listener);
  return () => logListeners.delete(listener);
}

function showCrash(id: string, crash: CrashReport) {
  library.crashes.set(id, crash);
  void goto(instanceHref(id));
}

function logFailure(operation: string) {
  void api.logUiError(`Game events: ${operation} failed`).catch(() => {});
}

function started(id: string) {
  library.setLaunch(id, { status: "running", since: Date.now() });
  void notify({
    kind: "success",
    title: t("notify.gameReady", { name: instanceName(id) }),
    body: t("notify.gameReadyBody"),
  });
  void refreshInstances();
  if (settings.afterLaunch === "minimize") {
    void getCurrentWindow()
      .minimize()
      .catch(() => logFailure("minimize"));
  } else if (settings.afterLaunch === "close") {
    void getCurrentWindow()
      .close()
      .catch(() => logFailure("close"));
  }
}

function exited({ instanceId: id, crash }: GameExited) {
  library.launches.delete(id);
  if (crash) showCrash(id, crash);
  void refreshInstances();
  if (settings.afterLaunch === "minimize" && settings.restoreAfterGame) {
    const window = getCurrentWindow();
    void window
      .unminimize()
      .then(() => window.setFocus())
      .catch(() => logFailure("restore window"));
  }
}

export class GameEvents {
  failed = $state(false);
  private subscriptions?: UnlistenFn[];

  disconnect() {
    const subscriptions = this.subscriptions;
    this.subscriptions = undefined;
    if (subscriptions) {
      void Promise.allSettled(subscriptions.map(async (stop) => stop()));
    }
  }

  async connect() {
    this.disconnect();
    this.failed = false;
    const subscriptions: UnlistenFn[] = [];
    this.subscriptions = subscriptions;
    const active = () => this.subscriptions === subscriptions;

    async function on<T>(event: string, handle: (payload: T) => void) {
      const stop = await listen<T>(event, ({ payload }) => {
        if (active()) handle(payload);
      });
      // A sibling subscription may already have failed while this one was pending.
      if (active()) subscriptions.push(stop);
      else await stop();
    }

    // Events received during startup are newer than the running-games snapshot.
    let changed: Set<string> | undefined = new Set();
    try {
      await Promise.all([
        on("launch-progress", reportLaunch),
        on("instance-importing", registerImport),
        on("content-progress", reportContent),
        on<string>("game-started", (id) => {
          changed?.add(id);
          started(id);
        }),
        on<GameExited>("game-exited", (game) => {
          changed?.add(game.instanceId);
          exited(game);
        }),
        on<string>("launch-request", (id) => void play(id)),
        on<GameLog>("game-log", (log) => {
          for (const listener of logListeners) listener(log);
        }),
      ]);
    } catch {
      if (active()) {
        this.disconnect();
        this.failed = true;
        logFailure("subscribe");
      }
      return;
    }
    if (!active()) return;

    const [crashes, running, requested] = await Promise.allSettled([
      api.takeMissedCrashes(),
      api.runningGames(),
      api.takeStartupLaunch(),
    ]);
    if (!active()) return;
    if (crashes.status === "fulfilled") {
      for (const [id, crash] of Object.entries(crashes.value)) {
        if (!changed.has(id)) showCrash(id, crash);
      }
    } else logFailure("read crash reports");
    if (running.status === "fulfilled") {
      for (const { id, stopping } of running.value) {
        if (changed.has(id) || library.launches.get(id)?.status === "running") continue;
        library.setLaunch(id, { status: "running", since: Date.now(), stopping });
      }
    } else logFailure("read running games");
    changed = undefined;
    if (requested.status === "fulfilled") {
      if (requested.value) void play(requested.value);
    } else logFailure("read launch request");

    void api.prefetchJava().catch(() => {});
    void prepareAll();
  }
}
