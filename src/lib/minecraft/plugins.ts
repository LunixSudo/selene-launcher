import type { DeclaredCommand, ServerHelp } from "#lib/local-servers.ts";
import type { CommandLine } from "./command-line.ts";
import type { Candidate, CommandHelp } from "./commands.ts";
import type { Grammar } from "./grammar.ts";
import { paperCommands } from "./paper.ts";
import { type Usage, usageSteps } from "./plugin-usage.ts";
import { modes, resourceNames, summonableEntities } from "./values.ts";

function argumentsFor(
  grammar: Grammar,
  param: string,
  prefix: string,
  players: readonly string[],
  plugins: readonly string[],
) {
  switch (param) {
    case "plugin":
      return plugins;
    case "player":
    case "players":
    case "playername":
    case "otherplayer":
    case "username":
    case "user":
    case "target":
    case "to":
    case "from":
      return players;
    case "effect":
      return resourceNames(grammar.registry("mob_effect"), prefix);
    case "mob":
    case "mobtype":
      return resourceNames(grammar.mobTypes(), prefix);
    case "entitytype":
      return summonableEntities(grammar, prefix);
    case "gamemode":
      return modes;
    case "item":
    case "itemname":
    case "material":
      return resourceNames(grammar.registry("item"), prefix);
    case "enchantmentname":
    case "enchantment":
      return resourceNames(grammar.registry("enchantment"), prefix);
    case "block":
      return resourceNames(grammar.registry("block"), prefix);
    default:
      return [];
  }
}

interface Command {
  label: string;
  source: string;
  usage: Usage;
}

function formCount(command: Command) {
  return command.usage.declared.length + (command.usage.learned?.length ?? 0);
}

interface CommandGroup {
  labels: Map<string, string>;
  declared: Set<string>;
  learned: Set<string>;
}

function resolveAlias(key: string, redirects: Map<string, string>) {
  const seen = new Set<string>();
  let current = key;
  while (true) {
    const target = redirects.get(current);
    if (!target) break;
    if (seen.has(target)) return key;
    seen.add(current);
    current = target;
  }
  for (const step of seen) redirects.set(step, current);
  return current;
}

export class PluginCommands {
  private readonly pluginNames: readonly string[];
  private readonly names = new Map<string, Command>();
  private readonly qualified = new Map<string, Command>();
  private readonly nested: boolean;

  constructor(
    commands: readonly DeclaredCommand[] | undefined,
    private readonly grammar: Grammar,
    help?: ServerHelp,
  ) {
    const vanilla = new Set(grammar.root.map((step) => step.name));
    this.nested = commands ? grammar.supports("1.21.4") : !grammar.legacy;
    this.pluginNames = [
      ...new Set(commands?.flatMap(({ plugin }) => (plugin ? [plugin] : []))),
    ].sort();
    if (commands) {
      for (const command of [...paperCommands(grammar), ...commands]) {
        const source = command.plugin ?? "commands.yml";
        const plugin = command.plugin?.toLowerCase();
        for (const name of [command.name, ...command.aliases]) {
          const entry = { label: name, source, usage: { declared: command.usage } };
          if (!vanilla.has(name) && !this.names.has(name)) this.names.set(name, entry);
          if (plugin && plugin !== "minecraft") {
            const label = `${plugin}:${name}`;
            this.qualified.set(label, { ...entry, label });
          }
        }
      }
    }
    if (help) this.learn(help, vanilla);
  }

  private table(name: string) {
    return name.includes(":") ? this.qualified : this.names;
  }

  private learn(help: ServerHelp, vanilla: ReadonlySet<string>) {
    const redirects = new Map<string, string>();
    const allowed = (name: string) => !vanilla.has(name) && !name.startsWith("minecraft:");
    for (const [label, forms] of Object.entries(help)) {
      const key = label.toLowerCase();
      if (!allowed(key)) continue;
      for (const form of forms) {
        if (typeof form === "string" || !("redirect" in form)) continue;
        const target = form.redirect.toLowerCase();
        if (allowed(target)) redirects.set(key, target);
      }
    }

    const groups = new Map<string, CommandGroup>();
    for (const [label, forms] of Object.entries(help)) {
      const key = label.toLowerCase();
      if (!allowed(key)) continue;
      const name = resolveAlias(key, redirects);
      let group = groups.get(name);
      if (!group) {
        const root = this.table(name).get(name);
        group = {
          labels: new Map([[name, name]]),
          declared: new Set(root?.usage.declared),
          learned: new Set(),
        };
        groups.set(name, group);
      }
      group.labels.set(key, label);
      const known = this.table(key).get(key);
      for (const usage of known?.usage.declared ?? []) group.declared.add(usage);
      for (const form of forms) {
        if (typeof form === "string") group.learned.add(form);
        else if ("usage" in form) group.declared.add(form.usage);
      }
    }

    for (const [name, group] of groups) {
      const root = this.table(name).get(name);
      const usage = { declared: [...group.declared], learned: [...group.learned] };
      for (const [key, label] of group.labels) {
        const table = this.table(key);
        const known = table.get(key);
        table.set(key, {
          label: known?.label ?? label,
          source: known?.source ?? root?.source ?? "help",
          usage,
        });
      }
    }
  }

  private accepts(start: number) {
    return start === 0 || this.nested;
  }

  addNames(options: Map<string, Candidate>, prefix: string, start: number, slash: boolean) {
    if (!this.accepts(start)) return;
    const lower = prefix.toLowerCase();
    for (const [key, command] of this.table(prefix)) {
      if (!key.startsWith(lower)) continue;
      const label = !start && !slash && key.startsWith("/") ? `/${command.label}` : command.label;
      const count = formCount(command);
      const example = command.usage.declared[0] ?? command.usage.learned?.[0];
      const detail = [command.source, count === 1 ? example : undefined]
        .filter(Boolean)
        .join(" · ");
      options.set(label, { label, separator: count > 0 ? " " : undefined, detail });
    }
  }

  complete(
    { words, current, prefix }: CommandLine,
    players: readonly string[],
    start: number,
  ): CommandHelp | undefined {
    if (!this.accepts(start)) return;
    const name = words[start];
    if (!name) return;
    const command = this.table(name).get(name.toLowerCase());
    if (!command) return;
    const given = words.slice(start + 1);
    const options = new Map<string, Candidate>();
    const hints = new Set<string>();
    const lower = prefix.toLowerCase();
    for (const { key = "", param, text, next } of usageSteps(command.usage, given)) {
      if (key && !prefix.startsWith(key)) {
        if (key.toLowerCase().startsWith(lower))
          options.set(key, { label: key, detail: text, follow: true });
        continue;
      }
      if (param) hints.add(text);
      const labels = param
        ? argumentsFor(this.grammar, param, prefix.slice(key.length), players, this.pluginNames)
        : [text];
      for (const value of labels) {
        const label = key + value;
        if (!label.toLowerCase().startsWith(lower)) continue;
        const detail = next || command.source;
        options.set(label, { label, separator: next ? " " : undefined, detail });
      }
    }
    if (!options.size && !hints.size) return;
    return {
      from: current.start,
      to: current.end,
      prefix,
      options: [...options.values()],
      usage: [...hints].join(" | ") || undefined,
    };
  }
}
