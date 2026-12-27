import { invoke } from "@tauri-apps/api/core";
import type { Instance } from "#lib/api.ts";
import type { LocalServer } from "#lib/local-servers.ts";
import type { PendingSelection } from "./catalog-queue.svelte.ts";

export type Profile = Pick<Instance, "id" | "version" | "createdAt" | "loader">;
export type Server = Pick<LocalServer, "id" | "version" | "engine" | "build">;
export type Destination =
  (Profile & { type: "instance"; world: string | null }) | (Server & { type: "server" });

export interface SavedQueue {
  target: Destination;
  items: PendingSelection[];
}

export function sameDestination(a: Destination, b: Destination) {
  if (a.id !== b.id || a.version !== b.version) return false;
  if (a.type === "server")
    return b.type === "server" && a.engine === b.engine && a.build === b.build;
  return (
    b.type === "instance" &&
    a.createdAt === b.createdAt &&
    a.loader?.loader === b.loader?.loader &&
    a.loader?.version === b.loader?.version
  );
}

export const catalogStore = {
  read: () => invoke<SavedQueue[]>("load_catalog_queue"),
  save: (queues: SavedQueue[]) => invoke<void>("save_catalog_queue", { queues }),
};

// Keep only the newest pending snapshot. Finish older writes first so they can't overwrite it. Wait
// for the save to reach disk before confirming the write or closing the window.
export class CatalogJournal {
  private latest = "[]";
  private written = "[]";
  private saving?: Promise<void>;

  constructor(private readonly store = catalogStore) {}

  async read() {
    const saved = await this.store.read();
    this.latest = this.written = JSON.stringify(saved);
    return saved;
  }

  update(queues: SavedQueue[]) {
    this.latest = JSON.stringify(queues);
    return this.flush();
  }

  flush(): Promise<void> {
    if (this.saving) return this.saving;
    if (this.written === this.latest) return Promise.resolve();
    this.saving = Promise.resolve().then(() => this.drain());
    return this.saving;
  }

  private async drain() {
    try {
      while (this.latest !== this.written) {
        const current = this.latest;
        await this.store.save(JSON.parse(current) as SavedQueue[]);
        this.written = current;
      }
    } finally {
      this.saving = undefined;
    }
  }
}
