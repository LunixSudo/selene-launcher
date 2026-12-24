interface Token {
  text: string;
  next: string;
  param?: string;
  key?: string;
}

const parameters = new Set([
  "name",
  "id",
  "number",
  "amount",
  "value",
  "count",
  "level",
  "numeric",
  "player",
  "players",
  "playername",
  "otherplayer",
  "username",
  "target",
  "duration",
  "time",
  "item",
  "itemname",
  "material",
  "block",
  "enchantment",
  "enchantmentname",
  "effect",
  "gamemode",
  "world",
  "message",
  "text",
  "line",
  "mob",
  "mobtype",
  "entitytype",
  "to",
  "from",
]);

function split(input: string, separators: string) {
  const parts: string[] = [];
  let start = 0;
  let depth = 0;
  for (let i = 0; i < input.length; i++) {
    const c = input.charAt(i);
    if ("<([".includes(c)) depth++;
    else if (">)]".includes(c)) depth = Math.max(0, depth - 1);
    else if (!depth && separators.includes(c)) {
      if (i > start) parts.push(input.slice(start, i));
      start = i + 1;
    }
  }
  if (start < input.length) parts.push(input.slice(start));
  return parts;
}

function first(input: string, group?: string): Token[] {
  const [head, ...tail] = split(input, " ");
  if (!head) return [];
  const next = tail.join(" ");
  const labeled = /^([\w-]+:)(<[\w-]+>|\[[\w-]+\])$/.exec(head);
  if (labeled?.[1] && labeled[2]) {
    const [, key, text] = labeled;
    return [{ key, text, param: text.slice(1, -1).toLowerCase(), next }];
  }
  const bracket =
    head.startsWith("[") && head.endsWith("]")
      ? "[]"
      : head.startsWith("<") && head.endsWith(">")
        ? "<>"
        : head.startsWith("(") && head.endsWith(")")
          ? "()"
          : undefined;
  const name = bracket ? head.slice(1, -1) : head;
  const choices = split(name, "|/");
  if (choices.length > 1)
    return choices.flatMap((choice) => first([choice, next].join(" ").trim(), bracket ?? group));
  if (bracket && /\s+[<[(]/.test(name)) {
    const [param, ...nested] = split(name, " ");
    if (param && nested.length)
      return first([bracket.charAt(0) + param + bracket.charAt(1), ...nested, next].join(" "));
  }
  const key = name.toLowerCase();
  if (bracket || (group && parameters.has(key)) || !/^[\w.*-]+$/.test(name)) {
    const text = bracket || !group ? head : group.charAt(0) + name + group.charAt(1);
    return [{ text, param: key, next }];
  }
  return [{ text: head, next }];
}

function brigadier(input: string): Token[] {
  const [head, ...tail] = split(input, " ");
  if (!head) return [];
  const next = tail.join(" ");
  const grouped =
    (head.startsWith("[") && head.endsWith("]")) || (head.startsWith("(") && head.endsWith(")"));
  const content = grouped ? head.slice(1, -1) : head;
  const choices = split(content, "|");
  if (choices.length > 1)
    return choices.flatMap((choice) => brigadier([choice, next].join(" ").trim()));
  if (grouped && content.includes(" ")) return brigadier([content, next].join(" ").trim());
  const param = /^<([\w.:-]+)>$/.exec(content)?.[1];
  if (param) return [{ text: head, param: param.toLowerCase(), next }];
  return /^[\w.:-]+$/.test(content) ? [{ text: content, next }] : [];
}

function steps(
  forms: readonly string[],
  supplied: readonly string[],
  parse: (form: string) => Token[],
) {
  let options = forms.flatMap((form) => parse(form));
  for (const word of supplied) {
    const next = new Set<string>();
    for (const option of options) {
      if (option.key && (!word.startsWith(option.key) || word.length === option.key.length))
        continue;
      if (option.next && (option.param || option.text === word)) next.add(option.next);
    }
    if (!next.size) return [];
    options = Array.from(next).flatMap((form) => parse(form));
  }
  return options;
}

export interface Usage {
  declared: readonly string[];
  learned?: readonly string[];
}

export function usageSteps({ declared, learned }: Usage, supplied: readonly string[]) {
  const options = steps(declared, supplied, first);
  if (learned?.length) options.push(...steps(learned, supplied, brigadier));
  return options;
}
