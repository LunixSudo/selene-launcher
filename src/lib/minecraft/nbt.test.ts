import { beforeAll, describe, expect, test } from "vitest";
import { completeCommand } from "#lib/server-console.ts";
import { type CommandGuide, loadCommands } from "./commands.ts";

let game: CommandGuide;
beforeAll(async () => {
  game = await loadCommands("1.20.4");
});

function labels(text: string, guide = game) {
  return guide.complete(text)?.options.map((x) => x.label) ?? [];
}

function accept(text: string, want: string, pos = text.length, guide = game) {
  const help = guide.complete(text, pos);
  const choice = help?.options.find((x) => x.label === want);
  if (!help || !choice) throw Error("Missing NBT completion");
  return completeCommand(text, help, choice);
}

describe("item data before 1.20.5", () => {
  test("uses item tags only while the older format is accepted", async () => {
    const source = "give @s diamond_sword{";
    expect(labels(`${source}Ench`)).toEqual(["Enchantments:"]);
    expect(labels(`${source}Ench`, await loadCommands("1.20.5"))).toEqual([]);
    expect(labels(`${source}Stored`)).toEqual([]);
    expect(labels("give @s enchanted_book{Stored")).toEqual(["StoredEnchantments:"]);
    expect(labels("give @s book{Stored")).toEqual([]);
    expect(labels(`${source}CustomModel`, await loadCommands("1.13.2"))).toEqual([]);
    expect(labels(`${source}CustomModel`, await loadCommands("1.14"))).toEqual([
      "CustomModelData:",
    ]);
    expect(labels(`${source}Damage:1,Da`)).toEqual([]);
    expect(labels('give @s book{display:{Name:\'{"text":"Книга, том 1"}\',Lo')).toEqual(["Lore:"]);
  });

  test("continues into the right enchantments and shows a level without inserting it", () => {
    const start = "execute as @a run give @s diamond_sword{Enchantments:";
    expect(labels(start)).toEqual(["["]);
    expect(labels(`${start}[`)).toEqual(["{"]);
    expect(labels(`${start}[{id:sha`)).toContain("sharpness");
    expect(labels('give @p enchanted_book{StoredEnchantments:[{id:"minec')).toContain(
      '"minecraft:mending"',
    );
    expect(labels(`${start}[{id:sharpness,`)).toEqual(["lvl:"]);
    expect(game.complete(`${start}[{id:sharpness,lvl:`)?.usage).toBe("<lvl>");
    expect(labels(`${start}[{id:sharpness,lvl:`)).toEqual([]);
    const typed = `${start}[{id:"minecraft:unbreaking",lvl:3s}],Unbreakable:1b} 2`;
    const result = accept(typed, '"minecraft:unbreaking"', typed.indexOf("unbreaking") + 3);
    expect(result.text).toBe(typed);
    expect(result.caret).toBe(typed.indexOf(",lvl"));
  });

  test("recognizes the numeric ID era and the effect changes in 1.20.2", async () => {
    const old = await loadCommands("1.12.2");
    expect(labels("give @p diamond_sword 1 0 {enc", old)).toEqual(["ench:"]);
    expect(labels("give @p diamond_sword 1 0 {ench:[{id:", old)).toEqual([]);
    expect(old.complete("give @p diamond_sword 1 0 {ench:[{id:")?.usage).toBe("<id>");
    const prev = await loadCommands("1.20.1");
    const potion = "give @s splash_potion{";
    expect(labels(`${potion}CustomP`, prev)).toContain("CustomPotionEffects:");
    expect(labels(`${potion}CustomPotionEffects:[{Id:`, prev)).toEqual([]);
    expect(labels(`${potion}CustomP`)).not.toContain("CustomPotionEffects:");
    expect(labels(`${potion}custom_potion_effects:[{id:reg`)).toEqual(["regeneration"]);
    expect(labels(`${potion}custom_potion_effects:[{show_`)).toEqual([
      "show_icon:",
      "show_particles:",
    ]);
    expect(labels(`${potion}Potion:long_swi`)).toEqual(["long_swiftness"]);
    expect(labels("give @s iron_axe{Potion")).toEqual([]);
  });

  test("uses potion IDs with their duration and strength variants in early releases", async () => {
    const old = "give @p potion 1 0 {Potion:";
    const modern = "give @p potion{Potion:";
    expect(labels(old, await loadCommands("1.8.9"))).toEqual([]);
    for (const version of ["1.9", "1.12.2"]) {
      const guide = await loadCommands(version);
      expect(labels(`${old}long_swi`, guide)).toEqual(["long_swiftness"]);
      expect(labels(`${old}strong_hea`, guide)).toEqual(["strong_healing"]);
      expect(labels(`${old}strong_slo`, guide)).toEqual([]);
      expect(labels(`${old}turtle`, guide)).toEqual([]);
      expect(labels(`${old}levitation`, guide)).toEqual([]);
    }
    for (const version of ["1.13", "1.13.1", "1.13.2", "1.14"]) {
      const guide = await loadCommands(version);
      expect(labels(`${modern}long_slow`, guide)).toContain("long_slow_falling");
      expect(labels(`${modern}strong_slo`, guide)).toEqual(["strong_slowness"]);
      expect(labels(`${modern}turtle`, guide)).toContain("turtle_master");
    }
  });

  test("retains sibling tags, attribute slots and block IDs", () => {
    expect(labels("clear @s iron_axe{CanDestroy:[oak_lo")).toContain("oak_log");
    expect(labels("give @p bow{CanPlaceOn:[stone, #minec")).toContain('"#minecraft:logs"');
    expect(labels("give @p bow{AttributeModifiers:[{Slot:ma")).toEqual(["mainhand"]);
    expect(labels("give @p bow{AttributeModifiers:[{AttributeName:generic.attack_")).toContain(
      "generic.attack_damage",
    );
    expect(labels("give @p crossbow{ChargedProjectiles:[{id:arr")).toContain("arrow");
    expect(labels("particle item splash_potion{Potion:long_swi")).toEqual(["long_swiftness"]);
    expect(labels("give @s stick{display:{Name:'unclosed {,Lo")).toEqual([]);
  });
});

test("changes effect, attribute and equipment keys at their own version boundaries", async () => {
  const summon = "summon zombie ~ ~ ~ {";
  const prev = await loadCommands("1.20.1");
  const trial = await loadCommands("1.21.4");
  const spring = await loadCommands("1.21.5");
  expect(labels(`${summon}Act`, prev)).toContain("ActiveEffects:");
  expect(labels(`${summon}Act`)).toEqual(["active_effects:"]);
  expect(labels(`${summon}active_effects:[{id:reg`)).toEqual(["regeneration"]);
  expect(labels(`${summon}Attributes:[{Name:generic.attack_`)).toContain("generic.attack_damage");
  expect(labels(`${summon}attributes:[{id:attack_`, trial)).toContain("attack_damage");
  expect(labels(`${summon}HandI`, trial)).toEqual(["HandItems:"]);
  expect(labels(`${summon}HandI`, spring)).toEqual([]);
  expect(labels(`${summon}equipment:{ma`, spring)).toEqual(["mainhand:"]);
  expect(labels(`${summon}drop_chances:{ch`, spring)).toEqual(["chest:"]);
  expect(labels(`${summon}equipment:{mainhand:{id:diamond_sw`, spring)).toContain("diamond_sword");
  expect(labels(`${summon}CustomName:{color:go`, spring)).toContain("gold");
  expect(labels(`${summon}CustomName:{color:go`, trial)).toEqual([]);
  expect(labels(`${summon}Passengers:[{id:zomb`, spring)).toContain("zombie");
  expect(labels(`${summon}IsB`)).toContain("IsBaby:");
  expect(labels("summon item ~ ~ ~ {NoA")).toEqual([]);
  expect(labels("summon armor_stand ~ ~ ~ {NoB")).toEqual(["NoBasePlate:"]);
});

test("supports nested item data in entity selectors, player equipment and block inventories", async () => {
  const trial = await loadCommands("1.21.4");
  const old = "execute as @a[nbt=!{SelectedItem:{id:diamond_sw";
  expect(labels(old)).toEqual(["diamond_sword"]);
  expect(labels("kill @e[type=item,nbt={Item:{tag:{Enchantments:[{id:mend")).toEqual(["mending"]);
  expect(labels("kill @e[type=item,nbt={Item:{com", trial)).toEqual(["components:"]);
  expect(labels("execute as @a[nbt={SelectedItem:{components:{ench", trial)).toContain(
    "enchantments:",
  );
  expect(
    labels(
      'summon item ~ ~ ~ {Item:{id:"minecraft:diamond_sword",components:{enchantments:{levels:{sha',
      trial,
    ),
  ).toContain("sharpness:");
  expect(labels('particle item{item:{id:"minecraft:diamond",components:{rarity:e', trial)).toEqual([
    "epic",
  ]);
  expect(labels("setblock ~ ~ ~ chest[facing=north]{Items:[{id:oak_log", trial)[0]).toBe("oak_log");
  expect(labels("setblock ~ ~ ~ chest{LootTable:chests/ab", trial)).toContain(
    '"chests/abandoned_mineshaft"',
  );
  expect(labels("setblock ~ ~ ~ stone{I", trial)).toEqual([]);
  expect(labels("data merge block ~ ~ ~ {Items:[{Sl", trial)).toEqual(["Slot:"]);
  expect(labels("data merge storage test:counter {Items:[{Sl", trial)).toEqual([]);
  expect(labels("data merge entity @e[limit=1] {Invu", trial)).toEqual(["Invulnerable:"]);
  expect(
    labels(
      'summon zombie ~ ~ ~ {HandItems:[{id:"minecraft:iron_axe",count:1},{id:minecraft:s',
      trial,
    ),
  ).toContain('"minecraft:stick"');
});

test("completes NBT paths by target and descends through lists", async () => {
  const trial = await loadCommands("1.21.4");
  expect(labels("data get entity @s Selec", trial)).toContain("SelectedItem");
  expect(labels("execute if data entity @s Inventory[0].co", trial)).toEqual([
    "components",
    "count",
  ]);
  expect(labels("data get entity @s Inventory[-1].tag.Ench")).toEqual(["Enchantments"]);
  expect(labels("data get entity @s SelectedItem.components.minec", trial)).toContain(
    '"minecraft:custom_name"',
  );
  expect(labels("data get entity @s SelectedItem.tag.Enchantments[].l")).toEqual(["lvl"]);
  expect(labels("data get block ~ ~ ~ Items[0].i")).toEqual(["id"]);
  expect(labels("data modify block ~ ~ ~ Items append from entity @s Sele")).toContain(
    "SelectedItem",
  );
  expect(labels("data get storage world:settings Inve")).toEqual([]);
  expect(labels("data get entity @s foo.Inventory[1].i")).toEqual([]);
  expect(labels("data get entity @s __proto__.i")).toEqual([]);
  const typed = "data get entity @s Inventory[0].tag.Enchantments[1].id 2";
  expect(accept(typed, "Enchantments", typed.indexOf("Enchantments") + 4).text).toBe(typed);
  expect(labels("data modify block ~ ~ ~ Items append value {id:diamond_swo")).toEqual([
    "diamond_sword",
  ]);
  expect(labels("data modify entity @s Health set value ")).toEqual([]);
  expect(labels("data modify entity @s HandItems[0].id set value diamond_sw")).toEqual([
    "diamond_sword",
  ]);
});

test("function arguments follow known signatures and hide fields already provided", async () => {
  const guide = await loadCommands("1.21.4");
  const world = guide.withResources({
    registries: { function: ["tools:spawn", "welcome", "#tools:start"] },
    packs: {},
    parameters: { "tools:spawn": ["who", "count", "where"], welcome: ["name"] },
  });
  expect(labels("function tools:spawn ", world)).toEqual(["{", "with"]);
  const command = "function tools:spawn ";
  expect(accept(command, "{", command.length, world).text).toBe("function tools:spawn {");
  expect(labels("function #tools:start ", world)).toEqual(["with"]);
  expect(labels("execute as @a run function tools:spawn ", world)).toEqual(["{", "with"]);
  expect(labels("function tools:spawn {", world)).toEqual(["who:", "count:", "where:"]);
  expect(labels("function tools:spawn {who:'Alex',w", world)).toEqual(["where:"]);
  expect(labels("execute as @a run function tools:spawn {where:{x:1,y:2}, c", world)).toEqual([
    "count:",
  ]);
  expect(labels("function tools:spawn {where:{x:1,y:", world)).toEqual([]);
  expect(world.complete("function tools:spawn {count:")?.usage).toBe("<count>");
  expect(labels("function minecraft:welcome {n", world)).toEqual(["name:"]);
  expect(labels("function #tools:start {", world)).toEqual([]);
  expect(labels("function tools:spawn {", guide)).toEqual([]);
  expect(labels("function constructor {", world)).toEqual([]);
});

test("paths retain quoted component names and filtered list entries", async () => {
  const guide = await loadCommands("1.21.4");
  const spring = await loadCommands("1.21.5");
  const list = "data get entity @s Inventory[";
  expect(labels(`${list}{Sl`, guide)).toEqual(["Slot:"]);
  expect(labels(`${list}{id:"minecraft:diamond",Sl`, guide)).toEqual(["Slot:"]);
  expect(labels(`${list}{id:"minecraft:diamond",Slot:0b}].co`, guide)).toContain("components");
  expect(labels('data get entity @s {Tags:["a.b"]}.SelectedItem.co', guide)).toContain(
    "components",
  );
  expect(labels('data get entity @s SelectedItem{id:"minecraft:iron_axe"}.co', guide)).toContain(
    "count",
  );
  expect(labels(`${list}0].components.custom_na`, guide)).toContain('"minecraft:custom_name"');
  expect(labels(`${list}0].components."minecraft:enchantments".le`, guide)).toEqual(["levels"]);
  expect(labels(`${list}0].components."minecraft:enchantments".levels.sha`, guide)).toContain(
    '"minecraft:sharpness"',
  );
  expect(labels(`${list}0].components."minecraft:enchantments".sha`, spring)).toContain(
    '"minecraft:sharpness"',
  );
  expect(
    labels(`${list}0].components."minecraft:potion_contents".custom_effects[0].du`, guide),
  ).toEqual(["duration"]);
  expect(labels(`${list}0].components."foo:unknown".du`, guide)).toEqual([]);
  expect(labels(`${list}{Slot:0b}].co`, guide)).toEqual(["components", "count"]);
  const typed = `${list}{Slot:0b}].components."minecraft:enchantments".levels."minecraft:mending"`;
  const edit = accept(typed, '"minecraft:enchantments"', typed.indexOf("enchantments") + 6, guide);
  expect(edit.text).toBe(typed);
  expect(
    labels('data modify entity @s HandItems[0].components."minecraft:rarity" set value ep', guide),
  ).toEqual(["epic"]);
  expect(
    labels(
      'data modify block ~ ~ ~ Items[{Slot:0b}].components."minecraft:potion_contents".potion set value long_swi',
      guide,
    ),
  ).toEqual(["long_swiftness"]);
});
