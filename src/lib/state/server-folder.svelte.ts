import { invoke } from "@tauri-apps/api/core";
import { serverError } from "#lib/i18n/local-servers.ts";
import { type Entry, parentFolder } from "#lib/server-files.ts";
import type { ServerWorkspace } from "./server-workspace.svelte.ts";

function byName(a: Entry, b: Entry) {
  return Number(b.directory) - Number(a.directory) || a.name.localeCompare(b.name);
}

function withDrafts(entries: Entry[], folder: string, drafts: Iterable<string>) {
  const added: Entry[] = [];
  let names: Set<string> | undefined;
  for (const draft of drafts) {
    if (parentFolder(draft) !== folder) continue;
    const name = draft.slice(draft.lastIndexOf("/") + 1);
    names ??= new Set(entries.map((entry) => entry.name));
    if (!names.has(name)) added.push({ name, directory: false, editable: true });
  }
  return added.length ? [...entries, ...added].sort(byName) : entries;
}

export function serverFolder(getWorkspace: () => ServerWorkspace, getPath: () => string) {
  let loaded = $state.raw<{ path: string; entries: Entry[] }>();
  let loading = $state(false);
  let error = $state("");
  let retry = $state(0);
  const items = $derived.by(() => {
    const path = getPath();
    // Повторное чтение той же папки сохраняет раскрытые ветки до ответа.
    const entries = loaded?.path === path ? loaded.entries : [];
    return withDrafts(entries, path, getWorkspace().session.drafts.keys());
  });

  $effect(() => {
    const path = getPath();
    const workspace = getWorkspace();
    void workspace.revision;
    void retry;
    let stale = false;
    loading = true;
    error = "";
    void invoke<Entry[]>("server_files", { id: workspace.session.id, path })
      .then((entries) => {
        if (!stale) loaded = { path, entries: entries.sort(byName) };
      })
      .catch((err) => {
        if (!stale) error = serverError(err);
      })
      .finally(() => {
        if (!stale) loading = false;
      });
    return () => {
      stale = true;
    };
  });

  return {
    get items() {
      return items;
    },
    get loading() {
      return loading;
    },
    get error() {
      return error;
    },
    reload() {
      retry++;
    },
  };
}
