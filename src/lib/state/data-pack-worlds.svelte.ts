import { api, type World } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";

export function worldOptions(worlds: World[], reserved?: string) {
  const counts = new Map<string, number>();
  for (const { name } of worlds) counts.set(name, (counts.get(name) ?? 0) + 1);
  const labels = worlds.map(({ folder, name }) =>
    name === reserved || counts.get(name) !== 1 ? `${name} (${folder})` : name,
  );
  const taken = new Set(labels);
  return worlds.map(({ folder, name }, index) => {
    const label = labels[index];
    if (label === name || folder === reserved || taken.has(folder)) return { value: folder, label };
    const numbered = folder.startsWith(name) && /^ \(\d+\)$/.test(folder.slice(name.length));
    return { value: folder, label: folder === name || numbered ? folder : label };
  });
}

/** The list and the catalog share the same verified folder while browsing data packs. */
export class DataPackWorlds {
  options = $state.raw<ReturnType<typeof worldOptions> | null>(null);
  error = $state("");
  private preferred = $state<string | null>(null);
  private revision = 0;

  constructor(private readonly instanceId: string) {}

  get folder() {
    return this.options?.find(({ value }) => value === this.preferred)?.value ?? null;
  }

  select(folder: string) {
    if (this.options?.some(({ value }) => value === folder)) this.preferred = folder;
  }

  connect() {
    void this.load();
    return () => {
      this.revision++;
      this.options = null;
      this.error = "";
    };
  }

  async load() {
    const revision = ++this.revision;
    this.options = null;
    this.error = "";
    try {
      const worlds = await api.worlds(this.instanceId);
      if (revision !== this.revision) return;
      this.options = worldOptions(worlds);
      // If the previous world disappeared, require a choice before writing to another.
      this.preferred ??= worlds[0]?.folder ?? null;
    } catch (error) {
      if (revision === this.revision) this.error = describeError(error);
    }
  }
}
