import { SvelteMap, SvelteSet } from "svelte/reactivity";
import {
  api,
  type CommandError,
  type ImportResult,
  isCommandError,
  type Source,
} from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { instanceHref } from "#lib/history.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { notify } from "#lib/notify.ts";
import { goto } from "$app/navigation";
import { projectKey } from "./catalog-search.svelte.ts";

const MAX_ACTIVE = 2;

interface ImportFailure {
  title: string;
  error: CommandError;
}

type Outcome =
  | { status: "added"; result: ImportResult }
  | { status: "failed"; error: CommandError }
  | { status: "skipped" };

export function isPackFile(path: string) {
  return /\.(mrpack|zip)$/i.test(path);
}

export class PackImports {
  readonly pending = new SvelteSet<string>();
  readonly byInstance = new SvelteMap<string, CommandError>();
  failures = $state<ImportFailure[]>([]);
  private readonly waiting: (() => void)[] = [];

  constructor(
    private readonly add: (result: ImportResult) => boolean,
    private readonly refresh: () => Promise<void>,
  ) {}

  async fromFiles(paths: readonly string[]) {
    const fresh = [...new Set(paths)].filter((path) => isPackFile(path) && !this.pending.has(path));
    const results = await Promise.all(
      fresh.map((path) => {
        const title = path.split(/[\\/]/).at(-1) || t("instances.import");
        return this.run(path, title, () => api.importPack(path));
      }),
    );
    if (results.length === 1 && results[0]) return announce(results[0]);

    const added = results.filter((item) => item.status === "added");
    if (added.length || results.some((item) => item.status === "failed")) {
      const complete =
        added.length === results.length && added.every((item) => !item.result.manual.length);
      void notify({
        kind: complete ? "success" : added.length ? "info" : "error",
        title: t("instances.import"),
        body: t("notify.importedCount", { count: added.length, total: results.length }),
        action: { label: t("instances.open"), run: () => goto("/") },
      });
    }
    return null;
  }

  async fromCatalog(source: Source, projectId: string, versionId: string | null, title: string) {
    const key = projectKey({ source, id: projectId });
    const result = await this.run(key, title, () =>
      api.installModpack(source, projectId, versionId, title),
    );
    return announce(result);
  }

  private async run(
    key: string,
    title: string,
    task: () => Promise<ImportResult>,
  ): Promise<Outcome> {
    if (this.pending.has(key)) return { status: "skipped" };
    if (this.pending.size === 0) this.failures = [];
    this.pending.add(key);
    if (this.pending.size > MAX_ACTIVE) {
      await new Promise<void>((ready) => this.waiting.push(ready));
    }
    try {
      const result = await task();
      return this.add(result) ? { status: "added", result } : { status: "skipped" };
    } catch (error) {
      if (isCommandError(error) && error.kind === "cancelled") return { status: "skipped" };
      return { status: "failed", error: this.fail(title, error) };
    } finally {
      this.pending.delete(key);
      this.waiting.shift()?.();
      if (this.pending.size === 0) await this.refresh();
    }
  }

  fail(title: string, cause: unknown) {
    const error: CommandError = isCommandError(cause)
      ? cause
      : { kind: "core", message: "unknown error" };
    if (error.instanceId) this.byInstance.set(error.instanceId, error);
    this.failures.push({ title, error });
    return error;
  }

  clearInstance(id: string) {
    this.byInstance.delete(id);
    this.failures = this.failures.filter(({ error }) => error.instanceId !== id);
  }
}

function announce(outcome: Outcome) {
  if (outcome.status === "skipped") return null;
  if (outcome.status === "failed") {
    void notify({
      kind: "error",
      title: t("instances.import"),
      body: describeError(outcome.error),
      action: { label: t("instances.open"), run: () => goto("/") },
    });
    return null;
  }
  const { instance, manual } = outcome.result;
  void notify({
    kind: manual.length ? "info" : "success",
    title: t("notify.imported"),
    body: t(manual.length ? "notify.manualImport" : "notify.importedBody", { name: instance.name }),
    action: { label: t("instances.open"), run: () => goto(instanceHref(instance.id)) },
  });
  return instance;
}
