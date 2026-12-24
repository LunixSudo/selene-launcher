import { expect, test } from "vitest";
import { loadCommands } from "./commands.ts";

test("plugin aliases and usage stay on one server and never replace the vanilla grammar", async () => {
  const vanilla = await loadCommands("1.21.4");
  const server = vanilla.withPlugins([
    {
      name: "warp",
      plugin: "Gates",
      aliases: ["w", "gate"],
      usage: ["set <name>", "remove <name>", "send <player> [warp]"],
    },
    { name: "gamemode", plugin: "Ranks", aliases: [], usage: ["<guest|regular> [player]"] },
    { name: "lobby", plugin: null, aliases: [], usage: [] },
  ]);
  const labels = (input: string) =>
    server.complete(input, input.length, ["Alex", "Sky"])?.options.map((o) => o.label);
  expect(labels("war")).toContain("warp");
  expect(labels("lob")).toContain("lobby");
  expect(labels("gate ")).toEqual(["set", "remove", "send"]);
  expect(labels("gates:w s")).toEqual(["set", "send"]);
  expect(labels("warp send S")).toEqual(["Sky"]);
  expect(server.complete("warp send Sky ")?.usage).toBe("[warp]");
  expect(server.complete("warp remove ")?.usage).toBe("<name>");
  expect(labels("warp xyz ")).toBeUndefined();
  expect(labels("ranks:gamemode ")).toEqual(["guest", "regular"]);
  expect(labels("gamemode ")).toContain("survival");
  expect(labels("minecraft:gamemode ")).toContain("survival");
  expect(labels("w ")).toContain("@a");
  expect(labels("execute as @a run warp ")).toEqual(["set", "remove", "send"]);
  expect(vanilla.complete("warp ")).toBeUndefined();
});

test("usage alternatives can have different tails, including nested optional values", async () => {
  const guide = (await loadCommands("1.21.4")).withPlugins([
    {
      name: "mail",
      aliases: [],
      plugin: "Mail",
      usage: ["[read|clear|clear [number]|clear <player> [number]|send [to] [message]]"],
    },
    {
      name: "lootbox",
      aliases: [],
      plugin: "Items",
      usage: ["<player> <item|numeric> [amount [itemmeta...]]"],
    },
    { name: "sky", aliases: [], plugin: "World", usage: ["<storm/sun> [duration]"] },
  ]);
  const help = (line: string) => guide.complete(line, line.length, ["Alex", "River"]);
  const labels = (line: string) => help(line)?.options.map((item) => item.label);
  expect(labels("mail ")).toEqual(["read", "clear", "send"]);
  expect(labels("mail s")).toEqual(["send"]);
  expect(labels("mail send A")).toEqual(["Alex"]);
  expect(help("mail send Alex ")?.usage).toBe("[message]");
  expect(help("mail clear Alex ")?.usage).toBe("[number]");
  expect(labels("sky ")).toEqual(["storm", "sun"]);
  expect(help("sky sun ")?.usage).toBe("[duration]");
  expect(labels("lootbox Alex diamond_swo")).toEqual(["diamond_sword"]);
  expect(labels("lootbox Alex ")).not.toContain("numeric");
  expect(help("lootbox Alex stone ")?.usage).toBe("[amount]");
  expect(help("lootbox Alex stone 1 ")?.usage).toBe("[itemmeta...]");
});

test("usage slots use the server's item, enchantment and entity registries", async () => {
  const commands = [
    { name: "trade", usage: ["<itemname|id> <amount>"] },
    { name: "buff", usage: ["<enchantmentname> [level]"] },
    { name: "spawner", usage: ["<mob> [delay]"] },
    { name: "paint", usage: ["<block> <material>"] },
    { name: "style", usage: ["<gamemode> <playername>"] },
  ].map((command) => ({ ...command, plugin: "Tools", aliases: [] }));
  const guide = (await loadCommands("1.21.4")).withPlugins(commands);
  const names = (line: string) =>
    guide.complete(line, line.length, ["Alex"])?.options.map((item) => item.label);
  expect(names("trade diamond_swo")).toEqual(["diamond_sword"]);
  expect(names("trade ")).not.toContain("itemname");
  expect(names("trade ")).not.toContain("id");
  expect(guide.complete("trade paper ")?.usage).toBe("<amount>");
  expect(names("buff sha")).toContain("sharpness");
  expect(names("spawner cree")).toContain("creeper");
  expect(names("spawner ")).not.toContain("player");
  expect(names("paint minecraft:oak_stai")).toContain("minecraft:oak_stairs");
  expect(names("paint dirt dia")).toContain("diamond");
  expect(names("style s")).toEqual(["spectator", "survival"]);
  expect(names("style survival ")).toEqual(["Alex"]);
  const old = (await loadCommands("1.18.2")).withPlugins(commands);
  expect(names("spawner breeze")).toEqual(["breeze"]);
  expect(old.complete("spawner breeze")?.options).toEqual([]);
});

test("labeled plugin arguments retain their prefix without inserting placeholders", async () => {
  const server = (await loadCommands("1.21.4")).withPlugins([
    {
      name: "brew",
      plugin: "Magic",
      aliases: [],
      usage: ["<clear|apply|effect:<effect> power:<power> duration:<duration>>"],
    },
  ]);
  const labels = (line: string) => server.complete(line)?.options.map((item) => item.label);
  expect(labels("brew ")).toEqual(["clear", "apply", "effect:"]);
  expect(labels("brew effect:spee")).toEqual(["effect:speed"]);
  expect(labels("brew effect:speed ")).toEqual(["power:"]);
  expect(server.complete("brew effect:speed power:")?.usage).toBe("<power>");
  expect(labels("brew effect:speed power:2 ")).toEqual(["duration:"]);
  expect(server.complete("brew effect:speed power:2 duration:")?.usage).toBe("<duration>");
  expect(server.complete("brew clear ")).toBeUndefined();
  expect(server.complete("brew other ")).toBeUndefined();
});

test("a Paper redirect reuses plugin arguments without guessing from a word like run in chat", async () => {
  const commands = [
    { name: "warp", aliases: ["home"], usage: ["send <player> [warp]", "list"], plugin: "Local" },
  ];
  const load = async (version: string) => (await loadCommands(version)).withPlugins(commands);
  const server = await load("1.21.4");
  const help = (line: string) => server.complete(line, line.length, ["Alex", "Steve"]);
  const labels = (line: string) => help(line)?.options.map((item) => item.label);
  expect(labels("execute as @a at @s run wa")).toContain("warp");
  expect(labels("return run local:h")).toEqual(["local:home"]);
  expect(labels("execute run return run warp ")).toEqual(["send", "list"]);
  expect(labels("help wa")).toContain("warp");
  expect(labels("help warp s")).toEqual(["send"]);
  expect(labels("minecraft:execute run home send A")).toEqual(["Alex"]);
  expect(help("execute run warp send Steve ")?.usage).toBe("[warp]");
  expect(help("say run warp send ")).toBeUndefined();
  expect(help("execute if run warp ")).toBeUndefined();
  expect(help("execute run minecraft:warp")).toBeUndefined();
  expect((await load("1.19.4")).complete("execute run warp ")).toBeUndefined();
});

test("Paper includes its own commands even with no plugins installed", async () => {
  const vanilla = await loadCommands("1.21.4");
  const server = vanilla.withPlugins([]);
  const labels = (line: string) =>
    server.complete(line, line.length, ["Alex"])?.options.map((item) => item.label);
  expect(vanilla.complete("paper ")).toBeUndefined();
  expect(labels("plu")).toContain("plugins");
  expect(labels("bukkit:pl")).toEqual(["bukkit:plugins", "bukkit:pl"]);
  expect(labels("tp")).toContain("tps");
  expect(labels("paper ent")).toEqual(["entity"]);
  expect(labels("paper entity ")).toEqual(["list"]);
  expect(server.complete("paper entity list ")?.usage).toBe("[filter]");
  expect(labels("paper playermobcaps A")).toEqual(["Alex"]);
  expect(labels("execute run paper debug ")).toEqual(["chunks"]);
  expect(labels("paper dumpitem ")).toEqual(["all"]);
  expect(labels("minecraft:plu")).toBeUndefined();
  expect(labels("ver")).toContain("version");
});

test("Paper version arguments follow the current plugin list without shadowing aliases", async () => {
  const vanilla = await loadCommands("1.21.4");
  const server = vanilla.withPlugins([
    { name: "warp", aliases: [], plugin: "Gates", usage: [] },
    { name: "gate", aliases: [], plugin: "Gates", usage: [] },
    { name: "jump", aliases: [], plugin: "Motion", usage: [] },
    { name: "version", aliases: [], plugin: "Inventory", usage: ["show"] },
  ]);
  const labels = (text: string) => server.complete(text)?.options.map((item) => item.label);
  expect(labels("bukkit:version g")).toEqual(["Gates"]);
  expect(labels("paper version ")).toEqual(["Gates", "Inventory", "Motion"]);
  expect(labels("inventory:version ")).toEqual(["show"]);
  expect(server.withPlugins([]).complete("version ")?.options).toEqual([]);
  expect(server.withPlugins([]).complete("version ")?.usage).toBe("[plugin]");
});

test("Paper 26.4 moves the Spigot commands without losing their short names", async () => {
  for (const version of ["1.21.4", "26.3", "26.4", "26.4.1"]) {
    const guide = (await loadCommands(version)).withPlugins([]);
    const current = version.startsWith("26.4");
    const names = (input: string) => guide.complete(input)?.options.map((item) => item.label) ?? [];
    for (const command of ["restart", "tps"]) {
      expect(names(command)).toContain(command);
      const full = (current ? "paper:" : "spigot:") + command;
      expect(names(full)).toEqual([full]);
      expect(names((current ? "spigot:" : "paper:") + command)).toEqual([]);
    }
    expect(names("spigot ")).toEqual(current ? [] : ["reload"]);
    expect(names("bukkit:tim")).toEqual(["bukkit:timings"]);
  }
});

test("Fabric help provides live literals and argument types without adding Paper commands", async () => {
  const ordinary = await loadCommands("1.21.4");
  const help = {
    skybase: [
      "(create|invite|list|badge)",
      "create <name> [public|private]",
      "invite <player>",
      "list",
      "badge <item>",
    ],
    sb: [{ redirect: "skybase" }],
    "/sculpt": ["sphere <block>"],
    "cloud:moon": ["mode <gamemode>"],
    limit: ["<count>"],
    gamemode: ["broken"],
    "minecraft:gamemode": ["broken"],
  };
  const server = ordinary.withHelp(help);
  const labels = (line: string) =>
    server.complete(line, line.length, ["Sky", "Alex"])?.options.map((c) => c.label);
  expect(labels("skyba")).toEqual(["skybase"]);
  expect(labels("skybase ")?.sort()).toEqual(["badge", "create", "invite", "list"]);
  expect(labels("skybase create moon ")).toEqual(["public", "private"]);
  expect(labels("sb invite S")).toEqual(["Sky"]);
  expect(labels("execute as @a at @s run skybase in")).toEqual(["invite"]);
  expect(labels("help cloud:mo")).toContain("cloud:moon");
  expect(labels("cloud:moon mode s")).toContain("survival");
  expect(labels("//sculpt sphere oak_l")).toContain("oak_log");
  expect(server.complete("limit ")?.usage).toBe("<count>");
  expect(labels("limit ")).toEqual([]);
  expect(labels("gamemode ")).toContain("creative");
  expect(labels("minecraft:gamemode ")).not.toContain("broken");
  expect(labels("paper ") ?? []).not.toContain("mobcaps");
  expect(ordinary.complete("skybase ")).toBeUndefined();
});

test("Paper declarations remain useful when server help only reports a command name", async () => {
  const base = (await loadCommands("1.21.4")).withPlugins([
    { name: "gates", plugin: "Waypoints", aliases: ["g"], usage: ["send <player>"] },
  ]);
  const server = base.withHelp({
    gates: [],
    g: [{ redirect: "gates" }],
    bycode: ["run <effect>"],
    alias: [{ redirect: "bycode" }],
    loop: [{ redirect: "loop" }],
  });
  expect(server.complete("g s")?.options[0]?.label).toBe("send");
  expect(server.complete("waypoints:g s")?.options[0]?.label).toBe("send");
  expect(server.complete("paper mo")?.options[0]?.label).toBe("mobcaps");
  expect(server.complete("alias run spe")?.options.map((c) => c.label)).toContain("speed");
  expect(server.complete("loop ")).toBeUndefined();
  expect(base.complete("bycode ")).toBeUndefined();
});

test("Brigadier literals keep their spelling even when plugins use the same word for a parameter", async () => {
  const ordinary = await loadCommands("1.21.4");
  const server = ordinary.withHelp({
    kits: ["(item|gamemode|player)", "item <item>", "gamemode <gamemode>", "player <player>"],
    badge: ["[<item>]"],
    arena: ["[world]"],
    timewarp: ["[<seconds>|infinite]"],
  });
  const labels = (line: string) =>
    server.complete(line, line.length, ["Sky"])?.options.map(({ label }) => label);
  expect(labels("kits ")?.sort()).toEqual(["gamemode", "item", "player"]);
  expect(labels("kits item oak_lo")).toContain("oak_log");
  expect(labels("kits player ")).toEqual(["Sky"]);
  expect(labels("arena ")).toEqual(["world"]);
  expect(labels("badge diamond_swo")).toEqual(["diamond_sword"]);
  expect(server.complete("badge ")?.usage).toBe("[<item>]");
  expect(labels("timewarp ")).toEqual(["infinite"]);
  expect(server.complete("timewarp ")?.usage).toBe("<seconds>");
});

test("help aliases inherit the complete usage even through chained redirects", async () => {
  const commands = (await loadCommands("1.21.4")).withHelp({
    a: [{ redirect: "b" }],
    b: [{ redirect: "c" }],
    c: [{ redirect: "planet" }],
    planet: ["(player|world)"],
    x: [{ redirect: "y" }],
    y: [{ redirect: "x" }],
  });
  expect(commands.complete("a ")?.options.map(({ label }) => label)).toEqual(["player", "world"]);
  expect(commands.complete("x ")).toBeUndefined();
});

test("plugin help uses descriptor syntax and reaches the canonical name through an alias", async () => {
  const ordinary = await loadCommands("1.21.4");
  const server = ordinary.withPlugins([]).withHelp({
    lp: [
      { redirect: "luckperms" },
      { usage: "user <user>" },
      { usage: "verbose <on|record|off|upload> [filter]" },
      { usage: "tree [scope] [player]" },
    ],
    luckperms: [],
    permission: [{ redirect: "luckperms" }],
  });
  const labels = (line: string) =>
    server.complete(line, line.length, ["Sky"])?.options.map(({ label }) => label);
  expect(labels("lp ")).toEqual(["user", "verbose", "tree"]);
  expect(labels("lp user ")).toEqual(["Sky"]);
  expect(labels("permission verbose ")).toEqual(["on", "record", "off", "upload"]);
  expect(labels("luckperms tree * ")).toEqual(["Sky"]);
  expect(server.complete("lp verbose record ")?.usage).toBe("[filter]");
  expect(server.complete("lp tree ")?.usage).toBe("[scope]");
});

test("an alias topic supplies the full name when Paper paginates it separately", async () => {
  const ordinary = await loadCommands("1.21.4");
  const server = ordinary.withPlugins([]).withHelp({
    lp: [{ redirect: "luckperms" }, { usage: "info" }],
  });
  expect(server.complete("luckp")?.options.map(({ label }) => label)).toEqual(["luckperms"]);
  expect(server.complete("luckperms ")?.options.map(({ label }) => label)).toEqual(["info"]);
});
