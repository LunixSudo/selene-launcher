import { expect, test } from "vitest";
import { position } from "./command-line.ts";
import { CommandGuide } from "./commands.ts";
import modern from "./data/commands.json";
import legacy from "./data/legacy.json";
import { type CommandTree, Grammar, type Step } from "./grammar.ts";

function tokens(step: Step) {
  switch (step.parser) {
    case undefined:
      return [step.name];
    case "block_pos":
    case "vec3":
      return ["~", "~1", "~"];
    case "vec2":
    case "column_pos":
    case "rotation":
      return ["~", "~"];
    case "bool":
      return ["true"];
    case "integer":
    case "time":
    case "float":
    case "double":
      return ["1"];
    case "entity":
    case "player":
      return ["@s"];
    case "entities":
    case "players":
      return ["@a"];
    default:
      return ["example"];
  }
}

function checkBranches(syntax: CommandTree) {
  const reached = new Set<readonly Step[]>();
  for (const version of Object.keys(syntax.roots)) {
    const grammar = new Grammar(version, syntax, { registries: {} });
    const guide = new CommandGuide(grammar);

    function visit(branch: readonly Step[], words: string[]) {
      reached.add(branch);
      const line = words.length ? `${words.join(" ")} ` : "";
      const result = guide.complete(line);
      const labels = new Set(result?.options.map((choice) => choice.label));
      for (const step of branch) {
        const path = [...words, ...tokens(step)];
        const next = grammar.next(step);
        if (step.parser) {
          if (!result?.usage?.includes(`<${step.name}>`))
            throw new Error(`${version} missing hint for ${line}${step.name}`);
        } else if (step.name.startsWith("minecraft:")) {
          if (!guide.complete(line + step.name)?.options.some((o) => o.label === step.name))
            throw new Error(`${version} missing qualified literal ${line}${step.name}`);
        } else if (!labels.has(step.name)) {
          throw new Error(`${version} missing literal ${line}${step.name}`);
        }
        const parsed = position(grammar, path);
        if (
          !parsed ||
          (next.length && next !== parsed.branch) ||
          (step.redirect !== undefined && !next.length)
        )
          throw new Error(`${version} cannot follow ${path.join(" ")}`);
        if (step.children !== undefined) {
          const children = syntax.branches[step.children];
          if (!children) throw new Error("Missing children");
          visit(children, path);
        }
      }
    }

    visit(grammar.root, []);
  }
  expect(reached.size).toBe(syntax.branches.length);
}

test("reaches the literals, argument hints and redirects in every reported branch", () => {
  checkBranches(modern);
});

test("reaches every branch of the legacy syntax, including execute detect", () => {
  checkBranches(legacy);
});
