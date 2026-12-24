import type { DeclaredCommand } from "#lib/local-servers.ts";
import type { Grammar } from "./grammar.ts";

function command(
  plugin: string,
  name: string,
  usage: string[] = [],
  aliases: string[] = [],
): DeclaredCommand {
  return { name, plugin, usage, aliases };
}

const bukkit = [
  command("Bukkit", "version", ["[plugin]"], ["ver", "about"]),
  command("Bukkit", "plugins", [], ["pl"]),
  command("Bukkit", "help", ["[page]"], ["?"]),
  command("Bukkit", "reload", [], ["rl"]),
  command("Bukkit", "timings"),
];

const paper = [
  command("Paper", "paper", [
    "chunkinfo [world]",
    "debug chunks",
    "dumpitem all",
    "dumplisteners tofile|<className>",
    "dumpplugins",
    "entity list [filter] [world]",
    "fixlight",
    "heap",
    "holderinfo [world]",
    "mobcaps [world]",
    "playermobcaps [player]",
    "reload",
    "syncloadinfo clear",
    "version [plugin]",
    "ver [plugin]",
  ]),
  command("Paper", "mspt"),
  command("Paper", "spark"),
];

export function paperCommands(grammar: Grammar): readonly DeclaredCommand[] {
  if (!grammar.supports("1.21.4")) return bukkit;
  const namespace = grammar.supports("26.4") ? "Paper" : "Spigot";
  const commands = [...bukkit, ...paper, command(namespace, "tps"), command(namespace, "restart")];
  if (namespace === "Spigot") commands.push(command("Spigot", "spigot", ["reload"]));
  return commands;
}
