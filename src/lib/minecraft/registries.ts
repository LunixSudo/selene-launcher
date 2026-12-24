import type { CommandResources } from "#lib/local-servers.ts";

type RegistryChanges = Record<string, Record<string, { add?: string; remove?: string }>>;

export const releaseOrder = new Intl.Collator("en", { numeric: true });

function registryAt(
  changes: RegistryChanges,
  key: string,
  version?: string,
  initial?: Iterable<string>,
) {
  const values = new Set(initial);
  if (!Object.hasOwn(changes, key)) return values;
  for (const [release, delta] of Object.entries(changes[key] ?? {})) {
    if (version && releaseOrder.compare(release, version) > 0) break;
    if (delta.remove) for (const id of delta.remove.split(" ")) values.delete(id);
    if (delta.add) for (const id of delta.add.split(" ")) values.add(id);
  }
  return values;
}

interface ComponentShape {
  fields?: readonly string[];
  compound?: boolean;
  list?: boolean;
  boolean?: boolean;
}

interface Catalog<T> {
  changes: Record<string, Record<string, string>>;
  properties: readonly T[];
}

type BlockStates = Record<string, readonly string[] | undefined>;

function indexProperties<T>(release: string, catalog?: Catalog<T>) {
  const index = new Map<string, T>();
  if (!catalog) return index;
  for (const [version, changes] of Object.entries(catalog.changes)) {
    if (release && releaseOrder.compare(version, release) > 0) break;
    for (const [key, names] of Object.entries(changes)) {
      const schema = catalog.properties[Number(key)];
      for (const name of names.split(" ")) {
        if (key === "0") index.delete(name);
        else if (schema) index.set(name, schema);
      }
    }
  }
  return index;
}

export interface GameTables {
  registries: RegistryChanges;
  advancements?: Catalog<readonly string[]>;
  blocks?: Catalog<BlockStates>;
  components?: Catalog<ComponentShape>;
}

export async function itemTables() {
  const [blocks, components] = await Promise.all([
    import("./data/blocks.json"),
    import("./data/components.json"),
  ]);
  return { blocks: blocks.default, components: components.default };
}

export class GameData {
  private readonly values = new Map<string, string[]>();
  private blocks?: Map<string, BlockStates>;
  private criteria?: Map<string, readonly string[]>;
  private components?: Map<string, ComponentShape>;

  constructor(
    readonly version: string,
    protected readonly tables: GameTables,
    protected resources?: CommandResources,
  ) {}

  protected setResources(resources: CommandResources) {
    this.resources = resources;
    for (const key of Object.keys(resources.registries)) this.values.delete(key);
  }

  supports(version: string) {
    return !this.version || releaseOrder.compare(this.version, version) >= 0;
  }

  blockProperties(id: string) {
    this.blocks ??= indexProperties(this.version, this.tables.blocks);
    return this.blocks.get(id.replace(/^minecraft:/, ""));
  }

  componentShape(path: string) {
    this.components ??= indexProperties(this.version, this.tables.components);
    return this.components.get(path);
  }

  private advancementIndex() {
    this.criteria ??= indexProperties(this.version, this.tables.advancements);
    return this.criteria;
  }

  advancementCriteria(id: string) {
    return this.advancementIndex().get(id.replace(/^minecraft:/, "")) ?? [];
  }

  registry(key: string) {
    const cached = this.values.get(key);
    if (cached) return cached;
    const initial = key === "advancement" ? this.advancementIndex().keys() : undefined;
    const values = registryAt(this.tables.registries, key, this.version, initial);
    if (key === "dimension") {
      for (const id of ["overworld", "the_end", "the_nether"]) values.add(id);
    }
    const local = this.resources?.registries[key];
    if (local) for (const id of local) values.add(id);
    const result = Array.from(values).sort();
    this.values.set(key, result);
    return result;
  }
}
