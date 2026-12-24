import type { CommandResources, DeclaredCommand, ServerHelp } from "#lib/local-servers.ts";
import { argumentColor } from "./colors.ts";
import { commandLine, position } from "./command-line.ts";
import { fieldAtCursor } from "./fields.ts";
import { type Grammar, loadGrammar, type Step } from "./grammar.ts";
import { particleHint } from "./particles.ts";
import { PluginCommands } from "./plugins.ts";
import { argumentValues } from "./values.ts";

export interface Candidate {
  label: string;
  detail?: string;
  swatch?: string;
  separator?: " " | "{";
  follow?: boolean;
}

export interface CommandHelp {
  from: number;
  to: number;
  prefix: string;
  options: readonly Candidate[];
  usage?: string;
}

function placeholder(step: Step) {
  return `<${step.name}>`;
}

const numeric = new Set([
  "integer",
  "float",
  "double",
  "time",
  "angle",
  "int_range",
  "float_range",
]);

function usage(args: readonly Step[], optional: boolean) {
  if (!args.length) return;
  const hint = args.map(placeholder).join(" | ");
  return optional ? `[${hint}]` : hint;
}

function outline(grammar: Grammar, step: Step) {
  if (step.redirect === "") return "<command>";
  const parts: string[] = [];
  let optional = false;
  for (let i = 0; i < 4; i++) {
    const next = grammar.next(step);
    const first = next[0];
    if (!first || next === grammar.root) break;
    if (step.executable && !optional) optional = true;
    const value =
      next.length === 1
        ? first.parser
          ? placeholder(first)
          : first.name
        : next.length <= 4
          ? `(${next.map((x) => (x.parser ? placeholder(x) : x.name)).join(" | ")})`
          : "…";
    parts.push(optional ? `[${value}]` : value);
    if (next.length !== 1) break;
    step = first;
  }
  return parts.join(" ") || undefined;
}

function matching<T extends string | Candidate>(options: readonly T[], prefix: string) {
  if (!prefix) return options;
  const wanted = prefix.toLowerCase();
  const afterUnderscore = `_${wanted}`;
  const afterSlash = `/${wanted}`;
  const bare = wanted.replace(/^["']/, "");
  const matches: T[] = [];
  const related: T[] = [];
  for (const candidate of options) {
    const label = (typeof candidate === "string" ? candidate : candidate.label).toLowerCase();
    const quoted = label.startsWith('"') || label.startsWith("'");
    if (
      label.startsWith(wanted) ||
      (quoted &&
        (label.startsWith(wanted, 1) ||
          (label.startsWith("minecraft:", 1) && label.startsWith(bare, 1 + "minecraft:".length))))
    )
      matches.push(candidate);
    else if (label.includes(afterUnderscore) || label.includes(afterSlash)) related.push(candidate);
  }
  return related.length ? matches.concat(related) : matches;
}

export class CommandGuide {
  private readonly plugins?: PluginCommands;

  constructor(
    private readonly grammar: Grammar,
    private readonly declared?: readonly DeclaredCommand[],
    private readonly learned?: ServerHelp,
  ) {
    if (declared || learned) this.plugins = new PluginCommands(declared, grammar, learned);
  }

  withPlugins(commands: readonly DeclaredCommand[]) {
    return new CommandGuide(this.grammar, commands, this.learned);
  }

  withHelp(usage: ServerHelp) {
    return new CommandGuide(this.grammar, this.declared, usage);
  }

  withResources(resources: CommandResources) {
    return new CommandGuide(this.grammar.withResources(resources), this.declared, this.learned);
  }

  get functionMacros() {
    return this.grammar.supports("1.20.2");
  }

  complete(
    text: string,
    pos = text.length,
    players: readonly string[] = [],
  ): CommandHelp | undefined {
    const line = commandLine(text, pos);
    if (!line) return;
    const grammar = this.grammar;
    const where = position(grammar, line.words, line.prefix);
    if (where?.unresolvedCommand !== undefined)
      return this.plugins?.complete(line, players, where.unresolvedCommand);
    if (!where?.branch.length) return;
    const help =
      where.command === "help" && !grammar.legacy && where.branch[0]?.parser === "greedy_string";
    const branch = help ? grammar.root : where.branch;
    const { current, prefix } = line;
    const hint = usage(
      where.branch.filter((step) => step.parser),
      where.optional,
    );
    const field = fieldAtCursor(grammar, line, branch, players, where.command);
    if (field) {
      const options = matching(field.values, field.prefix).map((label) => {
        const item: Candidate = { label, follow: /[=~:{[]$/.test(label) };
        if (field.palette) item.swatch = field.palette.get(label.replace(/^["']|["']$/g, ""));
        return item;
      });
      return {
        from: field.from,
        to: field.to,
        prefix: field.prefix,
        usage: field.usage ?? (!prefix ? hint : undefined),
        options,
      };
    }
    const root = grammar.acceptsCommand(branch);
    const suffix = current.text.slice(prefix.length);
    const extra = suffix.search(/[[{]/);
    const to = extra < 0 ? current.end : current.start + prefix.length + extra;
    const span = { from: current.start, to, prefix, usage: hint };
    const qualifiers =
      prefix.startsWith("minecraft:") || (prefix.length >= 2 && "minecraft:".startsWith(prefix));
    const options = new Map<string, Candidate>();
    for (const step of branch) {
      const separator =
        step.children !== undefined || step.redirect !== undefined ? " " : undefined;
      const suggest =
        !!separator && grammar.next(step).some((item) => !item.parser || !numeric.has(item.parser));
      if (step.parser) {
        const { parser } = step;
        if (parser === "nbt_compound_tag" && step.name === "arguments" && !current.text) {
          const names = grammar.functionParameters(line.words.at(-1) ?? "");
          if (names?.length)
            options.set("{", { label: "{", detail: names.join(", "), follow: true });
        }
        const detail = outline(grammar, step);
        const values = argumentValues(grammar, step, where.command, line, players);
        const choice = (label: string) => {
          if (step.parser === "objective_criteria" && label.endsWith(":minecraft."))
            return { label, follow: true };
          if (parser === "particle") {
            const hint = particleHint(grammar, label);
            if (hint) return { label, ...hint };
          }
          const item: Candidate = { label, separator, detail, follow: suggest };
          const color = argumentColor(parser, label);
          if (color) item.swatch = color;
          return item;
        };
        if (branch.length === 1) return { ...span, options: matching(values, prefix).map(choice) };
        for (const label of values) {
          if (!options.has(label)) options.set(label, choice(label));
        }
      } else {
        if (step.name.startsWith("minecraft:") && !qualifiers) continue;
        const label = root && qualifiers ? `minecraft:${step.name}` : step.name;
        options.set(label, { label, detail: outline(grammar, step), separator, follow: suggest });
      }
    }
    if (root)
      this.plugins?.addNames(options, prefix, line.words.length, text[current.start - 1] === "/");
    const matches = matching([...options.values()], prefix);
    if (!matches.length && !hint) return;
    return { ...span, options: matches };
  }
}

export async function loadCommands(version?: string) {
  return new CommandGuide(await loadGrammar(version));
}
