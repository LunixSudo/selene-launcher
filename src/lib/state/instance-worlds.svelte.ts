import { api, type World } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";

export function worldOptions(worlds: World[], reserved?: string) {
  const counts = new Map<string, number>();
  for (const { name } of worlds) counts.set(name, (counts.get(name) ?? 0) + 1);
  const choices = worlds.map(({ folder, name }) => ({
    folder,
    name,
    label: name === reserved || counts.get(name) !== 1 ? `${name} (${folder})` : name,
  }));
  const taken = new Set(choices.map(({ label }) => label));
  return choices.map(({ folder, name, label }) => {
    if (label === name || folder === reserved || taken.has(folder)) return { value: folder, label };
    const numbered = folder.startsWith(name) && /^ \(\d+\)$/.test(folder.slice(name.length));
    return { value: folder, label: folder === name || numbered ? folder : label };
  });
}

export class InstanceWorlds {
  entries = $state.raw<World[] | null>(null);
  error = $state("");
  options = $derived(this.entries && worldOptions(this.entries));
  #preferred = $state<string | null>(null);
  #playing = $state("");
  #readers = 0;
  #revision = 0;
  #running = false;

  constructor(readonly instanceId: string) {}

  get dataPackFolder() {
    return this.entries?.find(({ folder }) => folder === this.#preferred)?.folder ?? null;
  }

  selectDataPack(folder: string) {
    if (this.has(folder)) this.#preferred = folder;
  }

  get playFolder() {
    return this.entries ? this.#playing : "";
  }

  set playFolder(folder: string) {
    if (!folder || this.has(folder)) this.#playing = folder;
  }

  followRename(previous: string, next: string) {
    if (this.#playing === previous) this.#playing = next;
    if (this.#preferred === previous) this.#preferred = next;
  }

  watchGame(running: boolean) {
    if (this.#running && !running && this.#readers > 0) void this.load();
    this.#running = running;
  }

  connect() {
    if (this.#readers++ === 0) void this.load();
    return () => {
      if (--this.#readers > 0) return;
      this.#revision++;
      this.entries = null;
      this.error = "";
    };
  }

  async load() {
    const revision = ++this.#revision;
    this.entries = null;
    this.error = "";
    try {
      const entries = await api.worlds(this.instanceId);
      if (revision !== this.#revision) return;
      this.entries = entries;
      if (this.#playing && !this.has(this.#playing)) this.#playing = "";
      // If the target world disappears, require a new data pack destination even if others exist.
      this.#preferred ??= entries[0]?.folder ?? null;
    } catch (error) {
      if (revision === this.#revision) this.error = describeError(error);
    }
  }

  private has(folder: string) {
    return this.entries?.some((entry) => entry.folder === folder);
  }
}
