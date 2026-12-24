import type { CommandLine } from "./command-line.ts";

interface Container {
  path: string;
  list: boolean;
  used: Set<string>;
  key?: string;
  action?: string;
  type?: string;
  id?: string;
  index?: number;
}

function child(parent: Container) {
  return parent.list ? `${parent.path}[]` : `${parent.path}.${parent.key}`;
}

function skipSpace(value: string, start: number) {
  while (value[start] === " " || value[start] === "\t") start++;
  return start;
}

function unquote(value: string) {
  return value.trim().replace(/^["']|["']$/g, "");
}

// Only the unfinished path matters. Everything inside a quoted string is data.
export function currentTag(prefix: string, start: number, root: string) {
  const stack: Container[] = [];
  let quote = "";
  for (let i = start; i < prefix.length; i++) {
    const char = prefix[i];
    if (quote) {
      if (char === "\\") i++;
      else if (char === quote) quote = "";
      continue;
    }
    const parent = stack.at(-1);
    if (char === '"' || char === "'") {
      quote = char;
    } else if (char === "{" || char === "[") {
      if (stack.length >= 32 || (parent && !parent.list && !parent.key)) return;
      const path = parent ? child(parent) : root;
      stack.push({ path, list: char === "[", used: new Set() });
      start = i + 1;
    } else if (char === "}" || char === "]") {
      if (!parent || parent.list !== (char === "]")) return;
      stack.pop();
    } else if (char === "," && parent) {
      if (parent.key === "type" && i - start <= 258)
        parent.type = unquote(prefix.slice(start, i)).replace(/^minecraft:/, "");
      if (parent.key === "action") parent.action = unquote(prefix.slice(start, i));
      if (parent.key === "Name" || parent.key === "id") parent.id = unquote(prefix.slice(start, i));
      if (parent.list) parent.index = (parent.index ?? 0) + 1;
      parent.key = undefined;
      start = i + 1;
    } else if (char === ":" && parent && !parent.list && !parent.key) {
      const key = unquote(prefix.slice(start, i));
      if (!key) return;
      parent.key = key;
      parent.used.add(key.replace(/^minecraft:/, ""));
      start = i + 1;
    }
  }
  const parent = stack.at(-1);
  const key = !!parent && !parent.list && !parent.key;
  const path = !parent ? root : key ? parent.path : child(parent);
  const from = skipSpace(prefix, start);
  const token = prefix.slice(from + quote.length);
  if (!/^[\w.:\-/#*]*$/.test(token)) return;
  return {
    path,
    key,
    from,
    token,
    quote,
    used: parent?.used,
    action: parent?.action,
    type: parent?.type,
    ownerId: stack.findLast((container) => container.id)?.id,
    index: parent?.list ? (parent.index ?? 0) : undefined,
  };
}

export type Tag = NonNullable<ReturnType<typeof currentTag>>;

export function tagSpan(
  line: CommandLine,
  tag: Tag,
  options: readonly string[] | Map<string, string>,
  usage?: string,
  jsonString = false,
) {
  const names = options instanceof Map ? [...options.keys()] : options;
  const { current, prefix } = line;
  const { key, from } = tag;
  const next = current.text[prefix.length];
  const atStart = prefix.length === from;
  const beforeQuote = atStart && (next === '"' || next === "'");
  const quote = beforeQuote ? next : tag.quote;
  let to = prefix.length;
  if (atStart && (next === "{" || next === "[")) {
    if (names.length !== 1 || names[0] !== next) return;
    to++;
  } else {
    if (beforeQuote) to++;
    const end = key && !quote ? /^[\w.-]*/ : /^[\w.:\-/#*]*/;
    to += end.exec(current.text.slice(to))?.[0].length ?? 0;
    if (quote) {
      if (current.text[to] === quote) to++;
      else if (!/^[\]},]*$/.test(current.text.slice(to))) return;
    }
  }
  const separator = key && !/^\s+:/.test(current.text.slice(to)) ? ":" : "";
  if (key && current.text[to] === ":") to++;
  const values = names.map((name) => {
    const mark = jsonString ? '"' : quote || (/[:/#*]/.test(name) || /^\d+$/.test(name) ? '"' : "");
    return mark + name + mark + separator;
  });
  return {
    from: current.start + from,
    to: current.start + to,
    prefix: prefix.slice(from),
    values,
    palette: options instanceof Map ? options : undefined,
    usage,
  };
}
