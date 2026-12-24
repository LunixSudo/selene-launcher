import { beforeAll, describe, expect, test } from "vitest";
import { completeCommand } from "#lib/server-console.ts";
import { type CommandGuide, loadCommands } from "./commands.ts";

let game: CommandGuide;
let earlier: CommandGuide;

beforeAll(async () => {
  game = await loadCommands("1.21.4");
  earlier = await loadCommands("1.20.4");
});

function choices(text: string, guide = game) {
  return guide.complete(text)?.options.map((item) => item.label) ?? [];
}

function accept(text: string, label: string, guide = game, pos = text.length) {
  const help = guide.complete(text, pos);
  const choice = help?.options.find((x) => x.label === label);
  if (!help || !choice) throw Error("No matching particle suggestion");
  return completeCommand(text, help, choice);
}

describe("particle options", () => {
  test("preserves color channels and scale before the position on older versions", () => {
    const dust = "execute at @s run particle minecraft:dust ";
    for (const [typed, hint] of [
      ["", "<red>"],
      ["1 ", "<green>"],
      ["1 .5 ", "<blue>"],
      ["1 .5 0 ", "<scale>"],
      ["1 .5 0 1 ", "[<pos>]"],
    ] as const) {
      const result = earlier.complete(dust + typed);
      expect(result?.options).toEqual([]);
      expect(result?.usage).toBe(hint);
    }
    expect(earlier.complete("particle dust_color_transition 1 0 0 1 0 1 ")?.usage).toBe(
      "<to_blue>",
    );
    expect(choices(`${dust}1 0 0 2 ~ ~ ~ 1 1 1 0 5 f`, earlier)).toContain("force");
    expect(earlier.complete("particle shriek ")?.usage).toBe("<delay>");
    expect(earlier.complete("particle sculk_charge ")?.usage).toBe("<roll>");
  });
  test("continues through block properties and items before 1.20.5", () => {
    expect(choices("particle block oak_stairs[facing=ea", earlier)).toEqual(["east"]);
    expect(choices("particle falling_dust mine", earlier)).toContain("minecraft:stone");
    expect(accept("particle item diamond_sw", "diamond_sword", earlier).text).toBe(
      "particle item diamond_sword ",
    );
    expect(earlier.complete("particle item diamond_sword ")?.usage).toBe("[<pos>]");
    expect(accept("particle dus", "dust", earlier).text).toBe("particle dust ");
  });
  test("keeps the vibration origin only where the game still requires it", async () => {
    const origin = await loadCommands("1.18.2");
    expect(origin.complete("particle vibration 1 2 3 ")?.usage).toBe("<destination_x>");
    expect(earlier.complete("particle vibration 1 2 3 ")?.usage).toBe("<arrival_in_ticks>");
    expect(earlier.complete("particle vibration 1 2 3 10 ")?.usage).toBe("[<pos>]");
  });
  test("opens required data once and offers the next unused key", () => {
    expect(accept("/particle minecraft:dus", "minecraft:dust").text).toBe(
      "/particle minecraft:dust{",
    );
    const typed = "particle dus{scale:2.0}";
    expect(accept(typed, "dust", game, typed.indexOf("{"))).toEqual({
      text: "particle dust{scale:2.0}",
      caret: "particle dust{".length,
    });
    expect(accept("particle fla", "flame").text).toBe("particle flame ");
    expect(choices("particle dust{scale:1.0, ")).toEqual(["color:"]);
    expect(choices("particle dust_color_transition{from_color:[1f, 0f,0f], t")).toEqual([
      "to_color:",
    ]);
    expect(game.complete("particle dust{color:[0.5f,1f,")?.usage).toBe("<blue>");
    expect(game.complete("particle dust{color:[0.5f,1f,0f],scale:")?.usage).toBe("<scale>");
    expect(choices("particle dust{color:[1f,0f,0f],scale:1f} ~ ~ ~ 0 0 0 0 1 f")).toEqual([
      "force",
    ]);
  });
  test("uses each version's particle fields", async () => {
    const early = await loadCommands("1.21.2");
    const latest = await loadCommands("26.4.1");
    expect(choices("particle trail{", early)).toEqual(["target:", "color:"]);
    expect(choices("particle trail{")).toEqual(["target:", "color:", "duration:"]);
    expect(choices("particle trail{", await loadCommands("1.21"))).toEqual([]);
    expect(game.complete("particle trail{target:[3, ")?.usage).toBe("<y>");
    expect(choices("particle flash{")).toEqual([]);
    expect(choices("particle flash{", latest)).toEqual(["color:"]);
    expect(choices("particle tinted_leaves{", latest)).toEqual(["color:"]);
    expect(choices("particle dragon_breath{", latest)).toEqual(["power:"]);
    expect(choices("particle effect{", latest)).toEqual(["power:", "color:"]);
    expect(accept("particle instant_eff", "instant_effect", latest).text).toBe(
      "particle instant_effect ",
    );
    expect(choices("particle vibration{destination:{type:")).toEqual(["block"]);
    expect(choices("particle vibration{destination:{type:block,pos:[1, 2, 3]}, ")).toEqual([
      "arrival_in_ticks:",
    ]);
  });
  test("uses the chosen block to suggest legal properties and quotes plain string values", () => {
    const command = 'particle block{block_state:{Name:"minecraft:oak_stairs",Properties:{';
    expect(choices("particle block_marker{block_state:minec")).toContain('"minecraft:oak_stairs"');
    expect(choices(`${command}fa`)).toContain("facing:");
    expect(choices(`${command}facing:ea`)).toEqual(['"east"']);
    expect(choices(`${command}facing:"east",`)).not.toContain("facing:");
    expect(choices(`${command}waterlogged:t`)).toEqual(['"true"']);
    expect(choices("particle item{item:diamond_s")).toContain("diamond_sword");
    expect(choices('particle item{item:{id:"minecraft:dia')).toContain('"minecraft:diamond"');
    expect(choices('particle item{item:{id:"minecraft:diamond",components:{ra')).toContain(
      "rarity:",
    );
  });
});
