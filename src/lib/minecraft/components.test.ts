import { beforeAll, describe, expect, test } from "vitest";
import { parseCursor } from "#lib/completions/test-cursor.ts";
import { completeCommand } from "#lib/server-console.ts";
import { type CommandGuide, loadCommands } from "./commands.ts";

let game: CommandGuide;
beforeAll(async () => {
  game = await loadCommands("1.21.4");
});

function choices(text: string, guide = game) {
  return guide.complete(text)?.options.map((item) => item.label) ?? [];
}

function insert(text: string, label: string) {
  const { doc: source, pos } = parseCursor(text);
  const found = game.complete(source, pos);
  const choice = found?.options.find((item) => item.label === label);
  if (!found || !choice) throw new Error(`Missing completion ${label}`);
  return completeCommand(source, found, choice);
}

describe("item components", () => {
  const sword = "give @s diamond_sword[";
  const potion = "item replace entity @s weapon.mainhand with potion[potion_contents=";

  test("suggests each enchantment at the level used by that version", async () => {
    const next = await loadCommands("1.21.5");
    const start = `${sword}enchantments={`;
    expect(choices(`${sword}ench`)).toContain("enchantments=");
    expect(choices(`${sword}!ench`)).toContain("enchantments");
    expect(choices(`${start}le`)).toEqual(["levels:"]);
    expect(choices(`${start}le`, next)).not.toContain("levels:");
    expect(choices(`${start}sha`, next)).toEqual(["sharpness:"]);
    expect(choices(`${start}levels:{sha`)).toEqual(["sharpness:"]);
    expect(choices(`${start}levels:{sharpness:4,sha`)).toEqual([]);
    expect(choices(`${start}levels:{"minecraft:sha`)).toEqual(['"minecraft:sharpness":']);
    expect(choices(`${start}levels:{'minecraft:sharpness':4,sha`)).toEqual([]);
    expect(choices(`${start}levels:{sharpness:`)).toEqual([]);
    expect(game.complete(`${start}levels:{sharpness:`)?.usage).toBe("<level>");
    expect(choices(`${start}levels:{sharpness:4},show_in_tooltip:`)).toEqual(["false", "true"]);
    expect(choices(`${start}show`, next)).toEqual([]);
    expect(choices("give @s enchanted_book[stored_enchantments={levels:{men")).toEqual([
      "mending:",
    ]);
    expect(choices(`${sword}ench`, await loadCommands("1.20.4"))).toEqual([]);
  });

  test("uses the current field inside lists, escaped strings and typed values", () => {
    expect(choices(`${potion}{po`)).toEqual(["potion:"]);
    expect(choices(`${potion}{potion:'minecraft:swi`)).toEqual(["'minecraft:swiftness'"]);
    expect(choices(`${potion}swi`)).toEqual(["swiftness", "long_swiftness", "strong_swiftness"]);
    const effect = `${potion}{potion:'water',custom_effects:[{id:speed,duration:20},{`;
    expect(choices(`${effect}id:"minecraft:regen`)).toEqual(['"minecraft:regeneration"']);
    expect(choices(`${effect}id:regeneration,ampl`)).toEqual(["amplifier:"]);
    expect(choices(`${effect}id:regeneration,show_particles:f`)).toEqual(["false"]);
    expect(game.complete(`${effect}duration:`)?.usage).toBe("<duration>");
    expect(choices(`${effect}id:speed,i`)).toEqual(["show_icon:"]);
    expect(choices(`${sword}custom_data={title:"a,}\\"b",value:[1,2]},rarity=ep`)).toEqual([
      "epic",
    ]);
    expect(choices(`${sword}custom_data={title:"a,rar`)).toEqual([]);
    expect(choices(`${sword}custom_model_data={fl`)).toEqual(["flags:", "floats:"]);
    expect(choices(`${sword}custom_model_data={flags:[true,f`)).toEqual(["false"]);
  });

  test("uses the selected item's block and versioned attribute names", async () => {
    const field = "give @s oak_stairs[block_state={facing:";
    expect(choices(`${field}"ea`)).toEqual(['"east"']);
    expect(choices(`${field}east,fa`)).toEqual([]);
    expect(choices(`${sword}block_state={fa`)).toEqual([]);
    const attr = `${sword}attribute_modifiers=`;
    const modern = await loadCommands("26.4.1");
    expect(choices(`${attr}{modifiers:[{type:att`)).toContain("attack_damage");
    expect(choices(`${attr}[{type:att`, modern)).toContain("attack_damage");
    expect(choices(`${attr}[{operation:add_`, modern)).toContain("add_multiplied_base");
    expect(choices(`${attr}{modifiers:[{type:gen`, await loadCommands("1.20.5"))).toContain(
      "generic.attack_damage",
    );
    expect(choices(`${sword}tooltip_display={hidden_components:[ench`, modern)).toContain(
      "enchantments",
    );
    expect(choices(`${sword}max_damage=`)).toEqual([]);
    expect(game.complete(`${sword}max_damage=`)?.usage).toBe("<max_damage>");
  });

  test("leaves all text past the edited name or value alone", () => {
    const before = `${sword}enchantments={levels:{"minecraft:`;
    const result = insert(
      `${before}sha|xxx":4},show_in_tooltip:true},damage=5] 2`,
      '"minecraft:sharpness":',
    );
    expect(result).toEqual({
      text: `${before}sharpness":4},show_in_tooltip:true},damage=5] 2`,
      caret: `${before}sharpness":`.length,
    });
    expect(
      insert(`${potion}{potion:'minecraft:swi|xxx',custom_color:123}] 1`, "'minecraft:swiftness'")
        .text,
    ).toBe(`${potion}{potion:'minecraft:swiftness',custom_color:123}] 1`);
    expect(insert(`${sword}ench|xxx={levels:{}}]`, "enchantments=").text).toBe(
      `${sword}enchantments={levels:{}}]`,
    );
  });

  test("keeps local dimensions unique when a world defines a vanilla ID", () => {
    const world = game.withResources({
      registries: { dimension: ["overworld", "pack:sky"] },
      packs: {},
    });
    expect(choices("execute in over", world)).toEqual(["overworld"]);
  });

  test("distinguishes components from item predicates and preserves alternatives", async () => {
    const filter = "execute if items entity @s weapon.mainhand *[";
    for (const prefix of ["clear @a *[", filter]) {
      const match = choices(`${prefix}dam`);
      expect(match).toEqual(expect.arrayContaining(["damage", "damage=", "damage~"]));
      expect(choices(`${prefix}count~{ma`)).toEqual(["max:"]);
      expect(choices(`${prefix}count~{min:2,m`)).toEqual(["max:"]);
      expect(choices(`${prefix}damage~{dura`)).toEqual(["durability:"]);
      expect(choices(`${prefix}damage~{durability:{min:`)).toEqual([]);
      expect(game.complete(`${prefix}damage~{durability:{min:`)?.usage).toBe("<min>");
      expect(choices(`${prefix}!damage|dam`)).toContain("damage=");
      expect(choices(`${prefix}enchantments~[{ench`)).toEqual(["enchantments:"]);
      expect(choices(`${prefix}enchantments~[{enchantments:sha`)).toContain("sharpness");
      expect(choices(`${prefix}enchantments~[{enchantments:sharpness,levels:{ma`)).toEqual([
        "max:",
      ]);
      expect(choices(`${prefix}minecraft:count~{`)).toEqual(["min:", "max:"]);
    }
    const original = await loadCommands("1.20.5");
    expect(choices("clear @a *[enchantments~[{ench", original)).toEqual(["enchantment:"]);
    expect(choices("give @s stick[dam")).not.toContain("damage~");
    expect(choices("give @s stick[cou")).not.toContain("count=");
    expect(insert("clear @s *[dam|foo~{damage:2}]", "damage~").text).toBe(
      "clear @s *[damage~{damage:2}]",
    );
  });

  test("keeps the existing contents when completing a field beside a quote or bracket", () => {
    const full = "give @s stick[enchantments={levels:{sharpness:3}}]";
    expect(insert(full.replace("={", "=|{"), "{").text).toBe(full);
    expect(
      insert('give @s stick[enchantments={levels:{|"minecraft:sharpness":3}}]', '"mending":').text,
    ).toBe('give @s stick[enchantments={levels:{"mending":3}}]');
    expect(
      insert('give @s potion[potion_contents={potion:|"minecraft:water"}]', '"strong_healing"')
        .text,
    ).toBe('give @s potion[potion_contents={potion:"strong_healing"}]');
  });
});
