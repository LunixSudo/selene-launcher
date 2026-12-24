import { beforeAll, expect, test } from "vitest";
import { completeCommand } from "#lib/server-console.ts";
import { type CommandGuide, loadCommands } from "./commands.ts";

let json: CommandGuide;
let modern: CommandGuide;
beforeAll(async () => {
  json = await loadCommands("1.21.4");
  modern = await loadCommands("1.21.5");
});

function names(guide: CommandGuide, line: string) {
  return guide.complete(line)?.options.map((item) => item.label) ?? [];
}

test("quotes JSON names and string values, with plain booleans", () => {
  expect(names(json, 'tellraw @a {"te')).toEqual(['"text":']);
  expect(names(json, 'tellraw @a {"text":"Hi, Alex","bo')).toEqual(['"bold":']);
  expect(names(json, 'tellraw @a {"text":"Hi, Alex","bold":t')).toEqual(["true"]);
  expect(names(json, 'tellraw @a {"color":"dark_p')).toEqual(['"dark_purple"']);
  expect(names(json, 'title @a actionbar [{"text":"Hi, "},{"click')).toEqual(['"clickEvent":']);
  expect(names(json, 'bossbar add day {"color":"red","co')).not.toContain('"color":');
  expect(names(json, 'team modify Red prefix {"text":"opened, co')).toEqual([]);
});

test("enables SNBT, object and dialog fields by release", async () => {
  expect(names(modern, "tellraw @a {cl")).toEqual(["click_event:"]);
  expect(names(modern, "title @p subtitle {extra:[{text:'x'}, {co")).toEqual([
    "color:",
    "shadow_color:",
  ]);
  expect(names(modern, "give @s stick[custom_name={color:gold,bo")).toEqual(["bold:"]);
  expect(names(modern, "give @s stick[lore=[{te")).toEqual(["text:"]);
  expect(names(modern, "tellraw @a {obj")).toEqual([]);
  expect(names(modern, "tellraw @a {click_event:{action:show_")).toEqual([]);
  const recent = await loadCommands("26.4.1");
  expect(names(recent, "tellraw @a {obj")).toEqual(["object:"]);
  expect(names(recent, "tellraw @a {click_event:{action:show_")).toContain("show_dialog");
  expect(names(await loadCommands("1.21.3"), 'tellraw @a {"sha')).toEqual([]);
  expect(names(json, 'tellraw @a {"sha')).toEqual(['"shadow_color":']);
});

test("keeps click and hover payloads specific to the selected action", () => {
  expect(names(json, 'tellraw @a {"clickEvent":{"action":"suggest_command","')).toEqual([
    '"value":',
  ]);
  expect(names(modern, "tellraw @a {click_event:{action:'suggest_command',")).toEqual(["command:"]);
  expect(names(modern, "tellraw @a {click_event:{action:change_page,")).toEqual(["page:"]);
  expect(names(modern, "tellraw @a {hover_event:{action:show_text,")).toEqual(["value:"]);
  expect(names(modern, "tellraw @a {hover_event:{action:show_text,value:{te")).toEqual(["text:"]);
  expect(names(modern, "tellraw @a {hover_event:{action:show_item,id:diamond_swo")).toEqual([
    "diamond_sword",
  ]);
  expect(names(modern, "tellraw @a {hover_event:{action:show_entity,id:zomb")).toContain("zombie");
  expect(names(modern, "scoreboard objectives modify x numberformat styled {te")).toEqual([]);
});

test("preserves the rest of a quoted key/value pair in the editor", () => {
  const text = 'tellraw @a {"colx":"gold","text":"Привет"}';
  const help = json.complete(text, text.indexOf("x"));
  const option = help?.options.find((x) => x.label === '"color":');
  if (!help || !option) throw new Error("Missing JSON key");
  expect(completeCommand(text, help, option).text).toBe(
    'tellraw @a {"color":"gold","text":"Привет"}',
  );
});

test("replaces a whole quoted key or value when the cursor is before its opening quote", () => {
  const text = 'tellraw @a {"color":"gold","text":"Привет"}';
  for (const [before, replacement] of [
    ['"color":', '"font":'],
    ['"gold"', '"dark_red"'],
  ] as const) {
    const help = json.complete(text, text.indexOf(before));
    const option = help?.options.find((item) => item.label === replacement);
    if (!help || !option) throw new Error("Missing JSON completion");
    expect(completeCommand(text, help, option).text).toBe(text.replace(before, replacement));
  }
});

test("never replaces part of a quoted string containing spaces, commas or escapes", () => {
  for (const word of ["a,red", "red gold", 'a\\"gold']) {
    const text = `tellraw @a {"color":"${word}","text":"Hello"}`;
    const result = json.complete(text, text.indexOf(word));
    expect(result?.options ?? []).toEqual([]);
  }
});
