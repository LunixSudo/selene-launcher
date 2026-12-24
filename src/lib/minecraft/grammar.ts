import type { CommandResources } from "#lib/local-servers.ts";
import { GameData, type GameTables, itemTables, releaseOrder } from "./registries.ts";

export interface Step {
  name: string;
  parser?: string;
  registry?: string;
  min?: number;
  max?: number;
  executable?: boolean;
  children?: number;
  redirect?: string;
}

export interface CommandTree {
  roots: Record<string, number>;
  branches: readonly Step[][];
}

export class Grammar extends GameData {
  readonly root: readonly Step[];
  readonly legacy: boolean;
  private mobs?: string[];
  private afterExecute?: readonly Step[];

  constructor(
    version: string | undefined,
    private readonly tree: CommandTree,
    tables: GameTables,
    resources?: CommandResources,
  ) {
    const versions = Object.keys(tree.roots);
    const index = version
      ? versions.findLastIndex((v) => releaseOrder.compare(v, version) <= 0)
      : versions.length - 1;
    super(versions[Math.max(index, 0)] ?? "", tables, resources);
    this.legacy = !this.supports("1.13");
    const branch = tree.roots[this.version];
    if (branch === undefined || !tree.branches[branch]) throw new Error("Missing command tree");
    this.root = tree.branches[branch];
  }

  withResources(resources: CommandResources) {
    return new Grammar(this.version, this.tree, this.tables, resources);
  }

  packNames(enabled: boolean) {
    return Object.entries(this.resources?.packs ?? {})
      .filter(([, active]) => active === null || active === enabled)
      .map(([name]) => JSON.stringify(name));
  }

  functionParameters(id: string) {
    const name = id.replace(/^minecraft:/, "");
    const keys = this.resources?.parameters;
    return keys && Object.hasOwn(keys, name) ? keys[name] : undefined;
  }

  acceptsCommand(branch: readonly Step[]) {
    return branch === this.root || branch === this.afterExecute;
  }

  next(step: Step): readonly Step[] {
    const target = step.redirect ? this.root.find((item) => item.name === step.redirect) : step;
    const index = target?.children;
    if (step.redirect === "") {
      if (index === undefined) return this.root;
      // Before 1.13 execute accepts both detect and a nested command at this point.
      this.afterExecute ??= [...(this.tree.branches[index] ?? []), ...this.root];
      return this.afterExecute;
    }
    return index === undefined ? [] : (this.tree.branches[index] ?? []);
  }

  mobTypes() {
    if (this.mobs) return this.mobs;
    if (this.legacy) return [];
    // Not every mob has its own spawn egg, especially before 1.19.3.
    const names = new Set([
      "creaking_transient",
      "ender_dragon",
      "giant",
      "illusioner",
      "iron_golem",
      "snow_golem",
      "wither",
    ]);
    const egg = "_spawn_egg";
    for (const id of this.registry("item")) {
      if (id.endsWith(egg)) names.add(id.slice(0, -egg.length));
    }
    this.mobs = this.registry("entity_type").filter((id) => names.has(id));
    return this.mobs;
  }
}

export async function loadGrammar(version?: string) {
  if (version && /^1\.(?:[0-9]|1[0-2])(?:\.|$)/.test(version)) {
    const { default: legacy } = await import("./data/legacy.json");
    return new Grammar(version, legacy, legacy);
  }
  const [commands, changes, advancements, items] = await Promise.all([
    import("./data/commands.json"),
    import("./data/registries.json"),
    import("./data/advancements.json"),
    itemTables(),
  ]);
  return new Grammar(version, commands.default, {
    registries: changes.default,
    advancements: advancements.default,
    ...items,
  });
}
