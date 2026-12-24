import { snippetCompletion } from "@codemirror/autocomplete";
import { syntaxTree } from "@codemirror/language";
import type { EditorLanguage } from "#lib/editor-languages.ts";
import { type Choice, currentLine, type Source, select } from "./source.ts";

const words: Partial<Record<EditorLanguage, string>> = {
  Java: "abstract boolean break byte case catch char class continue default do double else enum extends final finally float for if implements import instanceof int interface long module native new null package permits private protected public record return sealed short static strictfp super switch synchronized this throw throws transient try var void volatile while yield true false String List Map Optional JavaPlugin Listener CommandSender Player Bukkit",
  Kotlin:
    "abstract actual annotation as break by catch class companion const constructor continue data do else enum expect external false final finally for fun if import in infix init inline inner interface internal is lateinit null object open operator out override package private protected public reified return sealed suspend this throw true try typealias val var when where while String Unit Int Boolean",
  Groovy:
    "as assert break case catch class def default else enum extends final finally for if implements import in interface new null package private protected public return static super switch this throw throws trait try while plugins dependencies repositories implementation compileOnly",
  Python:
    "and as assert async await break class continue def del elif else except False finally for from global if import in is lambda None nonlocal not or pass raise return True try while with yield",
  Lua: "and break do else elseif end false for function goto if in local nil not or repeat return then true until while",
  Rust: "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self Self static struct super trait true type unsafe use where while",
  Skript:
    "broadcast cancel command else execute if loop message options player remove send set stop trigger wait world",
};

const pluginMethods = [
  snippetCompletion("@Override\npublic void onEnable() {\n\t#{0}\n}", {
    label: "onEnable",
    detail: "JavaPlugin",
    type: "method",
  }),
  snippetCompletion("@Override\npublic void onDisable() {\n\t#{0}\n}", {
    label: "onDisable",
    detail: "JavaPlugin",
    type: "method",
  }),
  snippetCompletion(
    "@EventHandler\npublic void #{1:onJoin}(#{2:PlayerJoinEvent} event) {\n\t#{0}\n}",
    { label: "@EventHandler", type: "method" },
  ),
];

const events = [
  "on join",
  "on quit",
  "on chat",
  "on damage",
  "on death",
  "on load",
  "on command",
  "on respawn",
  "on right click",
  "on left click",
  "on break",
  "on place",
  "on spawn",
].map((label) => snippetCompletion(`${label}:\n\t#{0}`, { label, type: "event" }));

export function programming(language: EditorLanguage): Source {
  const options: Choice[] = (words[language]?.split(" ") ?? []).map((label) => ({
    label,
    type: "keyword",
  }));
  if (language === "Java") options.push(...pluginMethods);
  if (language === "Skript") options.push(...events);
  options.sort((a, b) => a.label.localeCompare(b.label, "en"));
  return (context) => {
    if (!options.length) return null;
    const { state, pos, explicit } = context;
    const { before, after } = currentLine(context);
    if (/^\s*(?:\/\/|#|--)/.test(before)) return null;
    const node = syntaxTree(state).resolveInner(pos, -1);
    if (/comment|string|textblock/i.test(node.name)) return null;
    const prefix =
      language === "Skript" && /^\s*on\s+[\w ]*$/.test(before)
        ? before.trimStart()
        : (/@?[\w$]*$/.exec(before)?.[0] ?? "");
    if (!explicit && !prefix) return null;
    const tail = /^[\w$]*/.exec(after)?.[0] ?? "";
    return select(pos - prefix.length, pos + tail.length, prefix, options);
  };
}
