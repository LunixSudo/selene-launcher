import { listen } from "@tauri-apps/api/event";
import { api, type ContentKind } from "#lib/api.ts";

interface FolderEvents {
  ready(): void;
  changed(): void;
  failed(): void;
}

// Tauri owns one watcher. A new tab must wait for the previous one to finish
// connecting and disconnecting, even when Svelte replaces the whole list.
let queue = Promise.resolve();

export function watchFolder(
  instanceId: string,
  kind: ContentKind,
  world: string | null,
  events: FolderEvents,
) {
  let active = true;
  const closed = Promise.withResolvers<void>();

  async function connect() {
    if (!active) return;
    const cleanup: (() => void | Promise<void>)[] = [];
    try {
      cleanup.push(
        await listen("content-changed", () => {
          if (active) events.changed();
        }),
      );
      if (!active) return;
      cleanup.push(
        await listen("content-watch-error", () => {
          if (active) events.failed();
        }),
      );
      if (!active) return;
      await api.watchContent(instanceId, kind, world);
      cleanup.push(api.unwatchContent);
      if (active) {
        events.ready();
        await closed.promise;
      }
    } catch {
      if (active) {
        events.failed();
        events.ready();
      }
    } finally {
      await Promise.allSettled(cleanup.map(async (stop) => stop()));
    }
  }

  queue = queue.then(connect);
  return () => {
    active = false;
    closed.resolve();
  };
}
