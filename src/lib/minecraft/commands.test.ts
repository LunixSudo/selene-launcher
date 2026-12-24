import { beforeAll, describe, expect, test } from "vitest";
import { type CommandGuide, loadCommands } from "./commands.ts";

let game: CommandGuide;
beforeAll(async () => {
  game = await loadCommands("1.21.4");
});

function choices(text: string, guide = game) {
  return guide.complete(text)?.options.map((item) => item.label) ?? [];
}

function hint(text: string, guide = game) {
  return guide.complete(text)?.usage;
}

describe("Minecraft command completion", () => {
  test("suggests the right saved names for teams, boss bars, triggers and score conditions", () => {
    const world = game.withResources({
      registries: {
        team: ["Blue", "Green"],
        objective: ["Gems", "Vote"],
        trigger: ["Vote"],
        bossbar: ["storm", "event:timer"],
      },
      packs: {},
    });
    expect(choices("team join ", world)).toEqual(["Blue", "Green"]);
    expect(choices("team add ", world)).toEqual([]);
    expect(choices("execute as @a[team=!b", world)).toEqual(["Blue"]);
    expect(choices("trigger ", world)).toEqual(["Vote"]);
    expect(choices("scoreboard players enable @a ", world)).toEqual(["Vote"]);
    expect(choices("scoreboard players add Alex ", world)).toEqual(["Gems", "Vote"]);
    expect(choices("scoreboard players add trigger ", world)).toEqual(["Gems", "Vote"]);
    expect(choices("execute as @a run minecraft:trigger ", world)).toEqual(["Vote"]);
    expect(choices("scoreboard objectives add ", world)).toEqual([]);
    expect(choices("execute if score @s ", world)).toEqual(["Gems", "Vote"]);
    expect(choices("execute as @a[scores={Gems=1..,v", world)).toEqual(["Vote="]);
    expect(choices("execute as @a[scores={Gems=1..,g", world)).toEqual([]);
    expect(choices("bossbar add ", world)).toEqual([]);
    expect(choices("bossbar set minecraft:st", world)).toEqual(["minecraft:storm"]);
    expect(choices("execute store result bossbar ev", world)).toEqual(["event:timer"]);
    expect(choices("execute as @a run bossbar get ev", world)).toEqual(["event:timer"]);
    expect(choices("scoreboard players add Alex ")).toEqual([]);
  });

  test("combines local data packs with bundled registries without changing other worlds", () => {
    const world = game.withResources({
      registries: {
        function: ["#tools:welcome", "city:lobby", "tools:spawn/hub", "test"],
        "worldgen/biome": ["season:cold"],
        dimension: ["season:sky"],
        block: ["#tools:tiles"],
        item: ["#gems"],
        item_modifier: ["tools:repair"],
        predicate: ["tools:check"],
        loot_table: ["city:tower"],
        recipe: ["tools:gold"],
      },
      packs: { "file/Город 2.zip": true, "file/tools": false, "file/local": null },
    });
    expect(choices("function city:", world)).toEqual(["city:lobby"]);
    expect(choices("function #to", world)).toEqual(["#tools:welcome"]);
    expect(choices("function hub", world)).toEqual(["tools:spawn/hub"]);
    expect(choices("function minecraft:", world)).toEqual(["minecraft:test"]);
    expect(choices("execute as @s run function ", world)).toContain("tools:spawn/hub");
    expect(choices("schedule function too", world)).toContain("tools:spawn/hub");
    expect(choices("execute if predicate too", world)).toContain("tools:check");
    expect(choices("execute if block ~ ~ ~ #to", world)).toContain("#tools:tiles");
    expect(choices("execute in se", world)).toContain("season:sky");
    expect(choices("execute in the_", world)).toContain("the_end");
    expect(choices("locate biome sea", world)).toContain("season:cold");
    expect(choices("recipe give @p too", world)).toContain("tools:gold");
    expect(choices("item modify entity @s weapon too", world)).toContain("tools:repair");
    expect(choices("loot give @s loot city:", world)).toContain("city:tower");
    expect(choices("clear @s #gem", world)).toContain("#gems");
    expect(choices("give @s #gem", world)).toEqual([]);
    expect(choices("datapack disable file/го", world)).toEqual(['"file/Город 2.zip"']);
    expect(choices('datapack enable "file/t', world)).toEqual(['"file/tools"']);
    expect(choices("datapack enable ", world)).not.toContain('"file/Город 2.zip"');
    expect(choices('datapack enable "file/tools" before ', world)).toContain('"file/Город 2.zip"');
    expect(choices('datapack enable "file/tools" before ', world)).not.toContain('"file/tools"');
    expect(choices("function ")).toEqual([]);
    expect(choices("execute in se")).not.toContain("season:sky");
    expect(choices("recipe give @p too")).not.toContain("tools:gold");
  });

  test("uses the old argument order, selector set and numeric placeholders before 1.13", async () => {
    const early = await loadCommands("1.2.5");
    expect(hint("/gamemode ", early)).toBe("<player>");
    expect(choices("gamemode ", early)).toEqual([]);
    expect(hint("gamemode Alex ", early)).toBe("<mode>");
    const classic = await loadCommands("1.7.10");
    expect(choices("/gamemode ", classic)).toEqual(["adventure", "creative", "survival"]);
    expect(choices("effect @", classic)).toEqual(["@a", "@p", "@r"]);
    expect(choices("effect @a ", classic)).not.toContain("speed");
    expect(hint("effect @a 1 ", classic)).toBe("[<seconds>]");
    expect(choices("give @p diamond_swo", classic)).toEqual(["diamond_sword"]);
    expect(choices("summon zom", classic)).toContain("Zombie");
    expect(choices("summon zom", classic)).not.toContain("zombie");
    expect(choices("playsound random.le", classic)).toContain("random.levelup");
    expect(choices("execute", classic)).toEqual([]);
    expect(choices("enchant @p sha", await loadCommands("1.8"))).toContain("sharpness");
    expect(choices("give @", await loadCommands("1.11.2"))).not.toContain("@s");
  });

  test("follows legacy execute, detect and scoreboard branches with historical item IDs", async () => {
    const legacy = await loadCommands("1.12.2");
    expect(choices("/effect ", legacy)).toContain("@s");
    expect(choices("/effect ", legacy)).not.toContain("give");
    expect(choices("/effect @a sp", legacy)).toContain("speed");
    expect(choices("/effect @a speed 30 1 ", legacy)).toEqual(["false", "true"]);
    expect(choices("kill @e[rm", legacy)).toEqual(["rm="]);
    expect(choices("kill @e[dist", legacy)).toEqual([]);
    expect(choices("kill @e[type=zom", legacy)).toContain("zombie");
    const run = "execute @a ~ ~ ~ ";
    expect(choices(run, legacy)).toEqual(expect.arrayContaining(["detect", "give", "execute"]));
    expect(choices(`${run}give @s wool`, legacy)).toEqual(["wool"]);
    expect(choices(`${run}detect ~ ~-1 ~ wool 0 ${run}summon par`, legacy)).toContain("parrot");
    expect(choices(`${run}give @s red_wo`, legacy)).not.toContain("red_wool");
    expect(choices(`${run}scoreboard teams option Dawn collisionRule `, legacy)).toContain(
      "pushOtherTeams",
    );
    expect(choices("gamerule keepInventory ", legacy)).toEqual(["false", "true"]);
    expect(hint("gamerule randomTickSpeed ", legacy)).toBe("[<value>]");
    expect(choices("advancement grant @s only story/", legacy)).toContain("story/mine_stone");
    expect(choices("recipe give @p diamond_", legacy)).toContain("diamond_pickaxe");
    expect(choices("replaceitem entity @s slot.weapon.", legacy)).toContain("slot.weapon.offhand");
    expect(choices("achievement", legacy)).toEqual([]);
    expect(choices("locate vi", legacy)).toContain("Village");
    expect(choices("stats entity @s set ", legacy)).toContain("SuccessCount");
    expect(choices("playsound entity.player.levelup ", legacy)).toContain("master");
  });

  test("respects legacy patch boundaries and old entity names", async () => {
    const before = await loadCommands("1.11");
    const after = await loadCommands("1.11.1");
    expect(choices("enchant @p swe", before)).toEqual([]);
    expect(choices("enchant @p swe", after)).toEqual(["sweeping"]);
    expect(choices("give @p iron_n", before)).toEqual([]);
    expect(choices("give @p iron_n", after)).toEqual(["iron_nugget"]);
    expect(choices("gamerule doEntity", await loadCommands("1.8"))).toEqual([]);
    expect(choices("gamerule doEntity", await loadCommands("1.8.1"))).toEqual(["doEntityDrops"]);
    const bear = await loadCommands("1.10.2");
    expect(choices("summon polar", bear)).toEqual(["PolarBear"]);
    expect(choices("summon polar", before)).toEqual(["polar_bear"]);
    expect(choices("setblock ~ ~ ~ magma", bear)).toEqual(["magma"]);
    expect(choices("achievement give achievement.open", bear)).toContain(
      "achievement.openInventory",
    );
    expect(choices("time set ", await loadCommands("1.3.1"))).toEqual(["day", "night"]);
  });

  test("completes criteria of the selected advancement, including nested selectors", async () => {
    const classic = await loadCommands("1.12.2");
    const newest = await loadCommands("26.4.1");
    expect(choices("advancement grant @a only minecraft:story/mine_stone ge")).toEqual([
      "get_stone",
    ]);
    expect(choices("advancement revoke @s only recipes/tools/diamond_pickaxe has_")).toEqual([
      "has_diamond",
      "has_the_recipe",
    ]);
    expect(
      choices("execute as @a run advancement grant @s only story/smelt_iron ", newest),
    ).toEqual(["iron"]);
    expect(choices("advancement test @a adventure/kill_all_mobs zom", classic)).toContain(
      "zombie_pigman",
    );
    expect(choices("advancement grant @a only adventure/kill_all_mobs minecraft:zo")).toContain(
      "minecraft:zombie",
    );
    expect(choices("advancement grant @a only custom:story/mine_stone ")).toEqual([]);
    const check = "execute as @a[advancements={story/smelt_iron=true,minecraft:story/mine_stone={";
    expect(choices(check)).toEqual(["get_stone="]);
    expect(choices(`${check}get_stone=f`)).toEqual(["false"]);
    expect(choices(`${check}get_stone=true,`)).toEqual([]);
    expect(
      choices("kill @a[advancements={adventure/kill_all_mobs={minecraft:creeper=true,minecraft:cr"),
    ).not.toContain("minecraft:creeper=");
    const withTail = `${check}ge=false}}] run say hello`;
    const pick = game.complete(withTail, check.length + 2);
    expect(pick?.from).toBe(check.length);
    expect(pick?.to).toBe(check.length + 3);
    expect(pick?.options[0]?.label).toBe("get_stone=");
  });

  test("provides a command tree for each stable release with a report", async () => {
    expect(choices("/")).toHaveLength(84);
    expect(choices("", await loadCommands("26.4.1"))).toHaveLength(94);
    expect(choices("gamemode ")).toEqual(["adventure", "creative", "spectator", "survival"]);
    expect(choices("gamemode sur")).toEqual(["survival"]);
    expect(choices("/minecraft:gamem")).toEqual(["minecraft:gamemode"]);
    expect(choices("  /gamemode creative @")).toEqual(
      expect.arrayContaining(["@a", "@p", "@r", "@s"]),
    );
    expect(choices("gamemode creative @")).not.toContain("@e");
    expect(choices("  # comment")).toEqual([]);
  });

  test("does not turn a required number into an example or swallow the next argument", () => {
    expect(choices("effect give @a sp")).toContain("speed");
    expect(choices("effect give @a minecraft:spe")).toEqual(["minecraft:speed"]);
    expect(hint("effect give @a speed ")).toContain("<seconds>");
    expect(choices("effect give @a speed ")).toEqual(["infinite"]);
    for (const seconds of ["30", "infinite"]) {
      const prefix = `effect give @a speed ${seconds} `;
      expect(hint(prefix)).toContain("<amplifier>");
      expect(choices(prefix)).toEqual([]);
      expect(choices(`${prefix}0 `)).toEqual(["false", "true"]);
      expect(choices(`${prefix}255 t`)).toEqual(["true"]);
      expect(choices(`${prefix}256 `)).toEqual([]);
      expect(hint(`${prefix}1 true `)).toBeUndefined();
    }
    expect(choices("effect give @a speed 0 ")).toEqual([]);
    expect(hint("give @s stone ")).toContain("<count>");
    expect(choices("give @s stone ")).toEqual([]);
    expect(hint("enchant @p minecraft:sharpness ")).toContain("<level>");
    expect(choices("enchant @p sha")).toContain("sharpness");
  });

  test("follows execute and return redirects and disambiguates positions", () => {
    const prefix = "/execute as @a at @s if entity @e[type=zombie,limit=1] run ";
    expect(choices(`${prefix}execute if block ~ ~-1 ~ stone run gamemode cr`)).toEqual([
      "creative",
    ]);
    expect(choices(`${prefix}return run time set n`)).toEqual(["night", "noon"]);
    expect(choices(`${prefix}give @s diamond_swo`)).toEqual(["diamond_sword"]);
    expect(choices("execute in minecraft:the_")).toEqual([
      "minecraft:the_end",
      "minecraft:the_nether",
    ]);
    expect(choices("tp @a 2 65.5 -4 fa")).toEqual(["facing"]);
    expect(choices("teleport @s ~ ~ ~ facing entity @e[limit=1] ")).toEqual(["eyes", "feet"]);
    expect(choices("xp add @s 10 ")).toEqual(["levels", "points"]);
    expect(choices("execute positioned ^ ^ ^1 run scoreboard players ")).toContain("add");
    expect(choices("execute if data storage demo:x {name:'run hi'} run say ")).toEqual([]);
    expect(choices("execute if data storage demo:x {name:'run hi'} run ga")).toContain("gamemode");
    expect(choices("say run gamem")).toEqual([]);
  });

  test("honours the cursor, leading slash, remaining arguments and numeric fields", () => {
    const command = "  /gamemode creaX Alex";
    const result = game.complete(command, command.indexOf("X"));
    expect(result).toMatchObject({ from: 12, to: 17 });
    expect(result?.options.map((item) => item.label)).toEqual(["creative"]);
    expect(choices("gamerule keepInv")).toEqual(["keepInventory"]);
    expect(choices("gamerule keepInventory ")).toEqual(["false", "true"]);
    expect(hint("gamerule randomTickSpeed ")).toContain("<value>");
    expect(choices("execute if score @s count matches 1.. run time set da")).toEqual(["day"]);
    expect(choices("give @s minecraft:stone[minecraft:custom_name='a b'] ")).toEqual([]);
    expect(hint("give @s minecraft:stone[minecraft:custom_name='a b'] ")).toContain("<count>");
    expect(choices("give @s minecraft:stone[minecraft:cus")).toContain("minecraft:custom_name=");
    expect(choices("kill @e[type=minecraft:zom")).toContain("minecraft:zombie");
    expect(choices("kill @e[type=!zom")).toContain("zombie");
    expect(choices("execute as @a[gamemode=s")).toContain("survival");
    expect(choices("kill @e[type=zombie,li")).toContain("limit=");
    expect(hint("kill @e[limit=")).toContain("<limit>");
    expect(choices("fill ~ ~ ~ ~1 ~1 ~1 st")).toContain("stone");
    expect(choices("fill ~ ~ ~ ~1 ~1 ~1 stone ")).toContain("replace");
  });

  test("suggests the properties of the actual block and replaces only the current field", async () => {
    const stairs = "setblock ~ ~ ~ minecraft:oak_stairs[";
    expect(choices(stairs)).toEqual(["facing=", "half=", "shape=", "waterlogged="]);
    expect(choices(`${stairs}facing=ea`)).toEqual(["east"]);
    expect(choices(`${stairs}facing=east,`)).not.toContain("facing=");
    expect(choices(`${stairs}facing=east, waterlogged=`)).toEqual(["true", "false"]);
    expect(choices("execute if block ~ ~-1 ~ furnace[lit=")).toContain("true");
    expect(choices("setblock ~ ~ ~ furnace[lit=true]")).toEqual([]);
    expect(choices("setblock ~ ~ ~ furnace[lit=true] ")).toContain("destroy");
    expect(choices("setblock ~ ~ ~ stone[")).toEqual([]);
    expect(choices("setblock ~ ~ ~ test:oak_stairs[")).toEqual([]);
    expect(choices("setblock ~ ~ ~ pale_oak_log[axis=")).toEqual(["x", "y", "z"]);
    expect(choices("setblock ~ ~ ~ pale_oak_log[axis=", await loadCommands("1.20.4"))).toEqual([]);
  });

  test("scopes selector arguments across quoted commas, nested tags and negated filters", () => {
    const lead = 'execute as @e[name="a,b",nbt={Foo:[{Bar:"a,ty"}]}, ';
    expect(choices(`${lead}ty`)).toEqual(["type="]);
    expect(choices(`${lead}name`)).toEqual([]);
    expect(choices(`${lead}type=!zom`)).toContain("zombie");
    expect(choices(`${lead}type=!zombie,ty`)).toEqual(["type="]);
    expect(choices(`${lead}type=zombie,ty`)).toEqual([]);
    expect(choices('kill @e[name="hello,ty')).toEqual([]);
    expect(choices("kill @e[nbt={Tags:['a','b'],ty")).toEqual([]);
    expect(choices("kill @s[li")).toEqual([]);
    expect(choices("kill @e[type=zombie]")).toEqual([]);
    expect(choices("kill @e[advancements={story/mine_s")).toContain("story/mine_stone=");
    expect(choices("kill @e[advancements={minecraft:story/mine_stone=")).toEqual(["false", "true"]);
    expect(hint("kill @e[scores={points=")).toBe("<range>");
    expect(choices("give @s stone[custom_data={x:1,cu")).toEqual([]);
    expect(choices("give @s stone[custom_data={x:1,y:2},cu")).toContain("custom_name=");
    expect(choices("give @s stone[custom_data={x:1},cu")).not.toContain("custom_data=");
  });

  test("loads early report formats, special sound, particle and world generation names", async () => {
    const aquatic = await loadCommands("1.13.2");
    const cliffs = await loadCommands("1.18.2");
    const wild = await loadCommands("1.19.2");
    const latest = await loadCommands("26.4.1");
    expect(choices("playsound entity.player.level", aquatic)).toContain("entity.player.levelup");
    expect(choices("particle ", aquatic)).toHaveLength(50);
    expect(choices("particle campfire", aquatic)).toEqual([]);
    expect(choices("locatebiome minecra", cliffs)).toContain("minecraft:plains");
    expect(choices("locatebiome minecraft:pl", cliffs)).toContain("minecraft:plains");
    expect(choices("locate buried", cliffs)).toContain("buried_treasure");
    expect(choices("placefeature oa", cliffs)).toContain("oak");
    expect(choices("locate biome mang", wild)).toContain("mangrove_swamp");
    expect(choices("locate structure an", wild)).toContain("ancient_city");
    expect(choices("place feature oa", latest)).toContain("oak");
    expect(choices("swing @a mainhand ", latest)).toEqual(["none", "stab", "whack"]);
    expect(choices("summon player")).toEqual([]);
    expect(choices("kill @e[type=pla")).toContain("player");
  });

  test("adapts inventory, display slots and scoreboard criteria to the release", async () => {
    const older = await loadCommands("1.20.1");
    const modern = await loadCommands("1.21.5");
    const latest = await loadCommands("26.4.1");
    expect(choices("scoreboard objectives setdisplay bel", older)).toEqual(["belowName"]);
    expect(choices("scoreboard objectives setdisplay bel")).toEqual(["below_name"]);
    expect(choices("item replace entity @s horse.a", older)).toContain("horse.armor");
    expect(choices("item replace entity @s horse.a")).toEqual([]);
    expect(choices("item replace entity @s armor.b")).toContain("armor.body");
    expect(choices("item replace entity @s sad", modern)).toEqual(["saddle"]);
    expect(choices("item replace entity @s horse.s", modern)).toEqual([]);
    expect(choices("execute if items entity @s armor.")).toContain("armor.*");
    expect(choices("execute if items entity @s armor.", latest)).toContain("armor.*");
    expect(choices("item replace entity @s armor.")).not.toContain("armor.*");
    const criteria = "scoreboard objectives add jumps ";
    const partial = game.complete(`${criteria}minecraft.cust`)?.options[0];
    expect(partial).toMatchObject({ label: "minecraft.custom:minecraft.", follow: true });
    expect(partial?.separator).toBeUndefined();
    expect(game.complete(`${criteria}minecraft.custom:minecraft.ju`)?.options[0]?.separator).toBe(
      " ",
    );

    expect(choices(`${criteria}teamkill.r`)).toContain("teamkill.red");
    expect(choices(`${criteria}killedByTeam.dark_`)).toContain("killedByTeam.dark_blue");
    expect(choices(`${criteria}minecraft.custom:minecraft.ju`)).toContain(
      "minecraft.custom:minecraft.jump",
    );
  });

  test("keeps registry changes and command arguments specific to the chosen version", async () => {
    const old = await loadCommands("1.13.2");
    const modern = await loadCommands("1.21.11");
    const newest = await loadCommands();
    expect(choices("give @s mac", old)).not.toContain("mace");
    expect(choices("effect give @a speed ", old)).not.toContain("infinite");
    expect(choices("effect give @a spe", old)).toContain("speed");
    expect(choices("enchant @a sha", old)).toContain("sharpness");
    expect(choices("summon armad", old)).toEqual([]);
    expect(choices("summon armad")).toContain("armadillo");
    expect(choices("gamerule keepInv", modern)).toEqual([]);
    expect(choices("gamerule keep_inv", modern)).toContain("keep_inventory");
    expect(choices("gamerule minecraft:keep_inventory ", modern)).toEqual(["false", "true"]);
    expect(choices("time set da", newest)).toContain("day");
    expect(choices("time set da", old)).toContain("day");
    expect(choices("give @s mac")).toContain("mace");
    expect(choices("effect give @a win")).toContain("wind_charged");
  });

  test("completes stored data by ID and random sequences only in their argument", () => {
    const world = game.withResources({
      registries: { storage: ["city:foo", "settings"], sequence: ["rain", "city:weather"] },
      packs: {},
    });
    expect(choices("data get storage ", world)).toEqual(["city:foo", "settings"]);
    expect(choices("execute store result storage se", world)).toEqual(["settings"]);
    expect(choices("execute if data storage city:", world)).toEqual(["city:foo"]);
    expect(choices("function city:task with storage se", world)).toEqual(["settings"]);
    expect(
      choices("data modify storage city:foo meta set from storage minecraft:s", world),
    ).toEqual(["minecraft:settings"]);
    expect(choices("data get storage settings ", world)).toEqual([]);
    expect(choices("random value 1..5 city:", world)).toEqual(["city:weather"]);
    expect(choices("random reset ra", world)).toEqual(["rain"]);
    expect(choices("data get storage ")).toEqual([]);
  });

  test("entity selectors include predicates from the current data pack", async () => {
    const world = game.withResources({
      registries: { predicate: ["city:spawn", "forest"] },
      packs: {},
    });
    const commands = ["execute as @a[predicate=", "clear @p[predicate=!"];
    for (const prefix of commands) {
      expect(choices(`${prefix}ci`, world)).toEqual(["city:spawn"]);
      expect(choices(`${prefix}minecraft:f`, world)).toContain("minecraft:forest");
    }
    expect(choices("clear @p[predicate=ci")).toEqual([]);
    const old = (await loadCommands("1.14.4")).withResources({
      registries: { predicate: ["city:spawn"] },
      packs: {},
    });
    expect(choices("clear @p[predicate=ci", old)).toEqual([]);
  });

  test("keeps text and dye swatches separate from player names and IDs", () => {
    function sample(text: string, label: string) {
      return game
        .complete(text, text.length, ["red"])
        ?.options.find((item) => item.label === label);
    }
    expect(sample('tellraw @a {"color":"re', '"red"')?.swatch).toBe("#ff5555");
    expect(sample("team modify Town color re", "red")?.swatch).toBe("#ff5555");
    expect(sample("team modify Town color re", "reset")?.swatch).toBeUndefined();
    expect(
      sample("scoreboard objectives setdisplay sidebar.team.re", "sidebar.team.red")?.swatch,
    ).toBe("#ff5555");
    expect(sample("scoreboard objectives add K teamkill.re", "teamkill.red")?.swatch).toBe(
      "#ff5555",
    );
    expect(sample("give @s shield[base_color=re", "red")?.swatch).toBe("#b02e26");
    expect(sample("give @s shield[banner_patterns=[{color:'bl", "'black'")?.swatch).toBe("#1d1d21");
    expect(sample("give re", "red")?.swatch).toBeUndefined();
    expect(sample("give @s stick[custom_name=", "red")?.swatch).toBeUndefined();
  });

  test("a client resource is offered only where that command is supported", async () => {
    const waypoints = await loadCommands("1.21.6");
    const latest = await loadCommands("26.4.1");
    const next = await loadCommands("26.3");
    const style = "waypoint modify @p style set ";
    expect(choices(style)).toEqual([]);
    expect(choices(style, waypoints)).toEqual(["bowtie", "default"]);
    expect(choices(`${style}minecraft:b`, latest)).toEqual(["minecraft:bowtie"]);
    expect(choices("posteffect add @a ", waypoints)).toEqual([]);
    expect(choices("posteffect add @a ", next)).toEqual([
      "blur",
      "creeper",
      "entity_outline",
      "invert",
      "spider",
    ]);
    expect(choices("posteffect remove @a minecraft:i", latest)).toEqual(["minecraft:invert"]);
    expect(choices("scoreboard objectives modify x numberformat styled ", latest)).toEqual([]);
  });

  test("help follows a complete nested command without taking over normal text", async () => {
    expect(choices("help effect ")).toEqual(["clear", "give"]);
    expect(choices("/help minecraft:effect give @s spe")).toContain("speed");
    expect(game.complete("help eff")?.options.find((x) => x.label === "effect")?.separator).toBe(
      " ",
    );
    expect(choices("execute as @a run help execute at @s run gamemode su")).toEqual(["survival"]);
    expect(choices("help teleport @s ~ ~ ~ facing ")).toContain("entity");
    expect(choices("say help gamemode su")).toEqual([]);
    const old = await loadCommands("1.12.2");
    expect(choices("help 1 ", old)).toEqual([]);
    expect(choices("help gamemode ", old)).toEqual([]);
  });

  test("selectors complete inside chat messages and leave regular words alone", () => {
    expect(choices("say @")).toContain("@a");
    expect(choices("say everyone in @a[gamemode=sur")).toEqual(["survival"]);
    expect(choices("tell @s Привет @e[type=zomb")).toContain("zombie");
    expect(choices("execute at @s run msg @p hello @a[team=")).toEqual([]);
    expect(choices("say hello@")).toEqual([]);
    expect(choices("say hello @e[type=cow] and @s[ty")).toEqual(["type="]);
    expect(choices("say hello @a everybody")).toEqual([]);
  });
});
