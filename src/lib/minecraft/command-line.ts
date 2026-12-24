import type { Grammar, Step } from "./grammar.ts";
import { particleInputs } from "./particles.ts";

export interface Word {
  start: number;
  end: number;
  text: string;
}

export interface CommandLine {
  words: string[];
  current: Word;
  prefix: string;
}

// Spaces inside a component, selector or SNBT string belong to the same argument.
function wordEnd(text: string, start: number) {
  let quote = "";
  let depth = 0;
  for (let i = start; i < text.length; i++) {
    const char = text[i];
    if (quote) {
      if (char === "\\") i++;
      else if (char === quote) quote = "";
    } else if (char === '"' || char === "'") {
      quote = char;
    } else if (char === "{" || char === "[" || char === "(") {
      depth++;
    } else if (char === "}" || char === "]" || char === ")") {
      depth = Math.max(0, depth - 1);
    } else if (!depth && (char === " " || char === "\t")) return i;
  }
  return text.length;
}

export function commandLine(text: string, pos: number): CommandLine | undefined {
  const offset = /^[ \t]*\$?\/?/.exec(text)?.[0].length ?? 0;
  if (pos < offset || pos > text.length || text[offset] === "#") return;
  const words: string[] = [];
  let start = offset;
  while (start < pos) {
    if (text[start] === " " || text[start] === "\t") {
      start++;
      continue;
    }
    const end = wordEnd(text, start);
    if (end >= pos) break;
    words.push(text.slice(start, end));
    start = end;
  }
  const end = wordEnd(text, start);
  return {
    words,
    current: { start, end, text: text.slice(start, end) },
    prefix: text.slice(start, pos),
  };
}

function coordinates(parser?: string) {
  switch (parser) {
    case "vec3":
    case "block_pos":
      return 3;
    case "vec2":
    case "column_pos":
    case "rotation":
      return 2;
    default:
      return 1;
  }
}

function coordinate(word: string) {
  return /^(?:[~^]?-?(?:\d+(?:\.\d*)?|\.\d+)|[~^])$/.test(word);
}

function accepts(step: Step, word: string) {
  if (!step.parser) return false;
  if (word.includes("$(")) return true;
  if (coordinates(step.parser) > 1) return coordinate(word);
  switch (step.parser) {
    case "bool":
      return word === "true" || word === "false";
    case "integer":
    case "double":
    case "float": {
      if (step.parser === "integer" && !/^-?\d+$/.test(word)) return false;
      const number = Number(word);
      return (
        Number.isFinite(number) &&
        number >= (step.min ?? -Infinity) &&
        number <= (step.max ?? Infinity)
      );
    }
    case "time":
      return /^-?(?:\d+\.?\d*|\.\d+)[dst]?$/.test(word);
    default:
      return true;
  }
}

function resolve(branch: readonly Step[], word: string, root: boolean) {
  const name = root ? word.replace(/^minecraft:/, "") : word;
  const literal = branch.find((step) => !step.parser && step.name === name);
  if (literal) return literal;
  const matches = branch.filter((step) => accepts(step, word));
  if (matches.length < 2) return matches[0];
  return (
    matches.find((step) => coordinates(step.parser) > 1) ??
    matches.find((step) => step.parser === "entities" || step.parser === "time") ??
    matches[0]
  );
}

export interface Position {
  branch: readonly Step[];
  command: string;
  optional: boolean;
  coordinate?: number;
  unresolvedCommand?: number;
}

export function position(
  grammar: Grammar,
  words: readonly string[],
  prefix = "",
): Position | undefined {
  let branch = grammar.root;
  let command = "";
  let optional = false;
  for (let index = 0; index < words.length; index++) {
    const word = words[index];
    if (!word) return;
    const root = grammar.acceptsCommand(branch);
    let step = resolve(branch, word, root);
    const help = !grammar.legacy && command === "help" && step?.parser === "greedy_string";
    if (help) step = resolve(grammar.root, word, true);
    if (!step) {
      if (root || help)
        return { branch: [], command: word, optional: false, unresolvedCommand: index };
      return;
    }
    if (root || help) command = step.redirect || step.name;
    if (step.parser === "message" && prefix.startsWith("@")) {
      return { branch: [step], command, optional: false };
    }
    if (step.parser === "particle") {
      for (const input of particleInputs(grammar, word)) {
        const part = words[++index];
        if (part === undefined)
          return {
            branch: [{ ...input, children: step.children, executable: step.executable }],
            command,
            optional: false,
          };
        if (!accepts(input, part)) return;
      }
    }
    for (let n = 1; n < coordinates(step.parser); n++) {
      const part = words[++index];
      if (part === undefined) return { branch: [step], command, optional: false, coordinate: n };
      if (!coordinate(part) && !part.includes("$(")) return;
    }
    branch = grammar.next(step);
    optional = !!step.executable;
  }
  return { branch, command, optional };
}
