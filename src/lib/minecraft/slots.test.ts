import { expect, test } from "vitest";
import { loadCommands } from "./commands.ts";

async function guide(version: string) {
  const game = await loadCommands(version);
  const local = game.withResources({
    registries: { slot_source: ["town:tools", "town:armor", "#town:kit"] },
    packs: {},
  });
  return (input: string) => local.complete(input)?.options.map((item) => item.label) ?? [];
}

test("item and execute expose world slot sources only when their parser allows them", async () => {
  for (const version of ["26.3", "26.4.1"]) {
    const choices = await guide(version);
    expect(choices("item replace entity @s town:t")).toEqual(["town:tools"]);
    expect(choices("execute if slots entity @a town:ar")).toEqual(["town:armor"]);
    expect(choices("execute unless items block ~ ~ ~ town:ar")).toEqual(["town:armor"]);
    expect(choices("item fill block ~ ~ ~ hotbar.")).toContain("hotbar.*");
    expect(choices("item replace entity @s town:tools ")).toContain("with");
  }
  const old = await guide("26.2");
  expect(old("item replace entity @s town:")).toEqual([]);
  expect(old("item replace entity @s hotbar.")).not.toContain("hotbar.*");
});

test("inline source suggestions follow the current object, its kind and its siblings", async () => {
  const choices = await guide("26.4.1");
  const input = "execute if slots entity @s ";
  expect(choices(`${input}{ty`)).toEqual(["type:"]);
  expect(choices(`${input}{type:"minecraft:sl`)).toEqual(['"minecraft:slot_range"']);
  expect(choices(`${input}{type:"minecraft:slot_range",source:"cont`)).toEqual(['"container"']);
  expect(choices(`${input}{type:slot_range,slots:"hotbar.`)).toContain('"hotbar.*"');
  expect(choices(`${input}{type:slot_range,slots:hotbar.`)).toContain('"hotbar.*"');
  expect(choices(`${input}{type:slot_range,slots:weapon,`)).toEqual(["source:"]);
  expect(
    choices(`${input}{type:group,terms:[{type:slot_range,slots:"weapon"},{type:con`),
  ).toContain("contents");
  expect(choices(`${input}{type:group,terms:[{type:filtered,slot_`)).toEqual(["slot_source:"]);
  expect(choices(`${input}{type:filtered,slot_source:"town:t`)).toEqual(['"town:tools"']);
  expect(choices(`${input}{type:contents,component:"minecraft:bu`)).toEqual([
    '"minecraft:bundle_contents"',
  ]);
  expect(choices(`${input}{type:limit_slots,slot_source:{type:slot_range,sl`)).toEqual(["slots:"]);
  expect(choices(`${input}{type:empty,sl`)).toEqual([]);
  expect(choices("item replace entity @s {type:group,terms:[{ty")).toEqual(["type:"]);
});

test("slot filters complete item ranges, exact components and nested predicates", async () => {
  const choices = await guide("26.4.1");
  const prefix = "execute if slots entity @s {type:group,terms:[{type:filtered,item_filter:";
  expect(choices(prefix)).toEqual(["{"]);
  expect(choices(`${prefix}{count:{`)).toEqual(["min:", "max:"]);
  expect(choices(`${prefix}{count:{min:1,`)).toEqual(["max:"]);
  expect(choices(`${prefix}{count:3,co`)).toEqual(["components:"]);
  expect(choices(`${prefix}{components:{"minecraft:enchan`)).toContain('"minecraft:enchantments":');
  expect(choices(`${prefix}{components:{"minecraft:enchantments":{sha`)).toContain("sharpness:");
  expect(choices(`${prefix}{predicates:{dama`)).toEqual(["damage:"]);
  expect(choices(`${prefix}{predicates:{"minecraft:damage":{durability:{mi`)).toEqual(["min:"]);
  expect(choices(`${prefix}{predicates:{damage:{damage:{max:1},`)).toEqual(["durability:"]);
  expect(choices(`${prefix}{predicates:{container:{items:{contains:[{items:diamond_sw`)).toContain(
    "diamond_sword",
  );
  expect(choices(`${prefix}{predicates:{container:{items:{count:[{test:{count:{ma`)).toEqual([
    "max:",
  ]);
  expect(choices(`${prefix}{predicates:{unknown:{`)).toEqual([]);
  expect(choices(`${prefix}{components:{custom_data:{`)).toEqual([]);
});

test("potion predicates switch from names to effect tests at 26.3", async () => {
  const modern = await guide("26.3");
  const old = await guide("26.2");
  const prefix = "clear @a *[potion_contents~";
  expect(old(`${prefix}swif`)).toContain("swiftness");
  expect(old(`${prefix}{eff`)).toEqual([]);
  expect(modern(`${prefix}swif`)).toEqual([]);
  expect(modern(`${prefix}{potions:swif`)).toContain("swiftness");
  expect(modern(`${prefix}{effects:{contains:[{spe`)).toContain("speed:");
  expect(modern(`${prefix}{effects:{contains:[{"minecraft:speed":{visible:f`)).toEqual(["false"]);
  expect(modern(`${prefix}{effects:{count:[{test:{haste:{duration:{mi`)).toEqual(["min:"]);
  expect(modern(`${prefix}{effects:{size:{max:3,`)).toEqual(["min:"]);
  expect(modern("clear @s *[container~{items:{contains:[{predicates:{trim:{pattern:sen")).toContain(
    "sentry",
  );
});
