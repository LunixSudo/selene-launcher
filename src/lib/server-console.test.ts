import { expect, test } from "vitest";
import { loadCommands } from "./minecraft/commands.ts";
import {
  CommandHistory,
  commandMenu,
  commandText,
  completeCommand,
  invalidCommand,
} from "./server-console.ts";

test("the selected suggestion fits even when the log is resized to its minimum", () => {
  for (let height = 70; height <= 336; height++) {
    const { rows, rowHeight, footerHeight, maxHeight } = commandMenu(height);
    expect(rows).toBeGreaterThanOrEqual(2);
    expect(rows).toBeLessThanOrEqual(5);
    expect(rows * rowHeight + footerHeight + 10).toBeLessThanOrEqual(maxHeight);
    expect(maxHeight).toBeLessThanOrEqual(height + 18);
  }
  expect(commandMenu(70).rows).toBe(2);
  expect(commandMenu(174).rows).toBe(5);
});

test("validates the bytes that will reach the server after stripping the slash", () => {
  const command = `say ${"я".repeat(16_382)}`;
  expect(commandText(` / ${command}  `)).toBe(command);
  expect(invalidCommand(`/${command}`)).toBe(false);
  expect(invalidCommand(`/${command}!`)).toBe(true);
  expect(invalidCommand(`say ${"🦊".repeat(8191)}`)).toBe(false);
  expect(invalidCommand(`say ${"🦊".repeat(8192)}`)).toBe(true);
  expect(invalidCommand("say hello\rstop")).toBe(true);
  expect(invalidCommand("say hello\nlist")).toBe(true);
  expect(invalidCommand("say hello\u0000world")).toBe(true);
  for (const draft of ["\nhelp", "list\u2029", "say\u2028stop", "/\tlist", "say \udfff"])
    expect(invalidCommand(draft)).toBe(true);
});

test("history restores the unfinished command and retains only recent successful entries", () => {
  const history = new CommandHistory();
  expect(history.move(-1, "/unfin")).toBe("/unfin");
  for (let n = 0; n < 60; n++) history.remember(`say ${n}`);
  history.remember("say 59");
  expect(history.move(-1, "help")).toBe("say 59");
  expect(history.move(-1, "")).toBe("say 58");
  expect(history.move(1, "")).toBe("say 59");
  expect(history.move(1, "")).toBe("help");
  for (let n = 0; n < 60; n++) history.move(-1, "");
  expect(history.move(-1, "")).toBe("say 10");
  history.reset();
  expect(history.move(-1, "again")).toBe("say 59");
  expect(history.move(1, "")).toBe("again");
  expect(new CommandHistory().move(-1, "")).toBe("");
});

test("Tab completes just the selected part, including players in nested commands", async () => {
  const game = await loadCommands("1.21.4");
  function accept(input: string, word: string, cursor = input.length) {
    const help = game.complete(input, cursor, ["Sky", "Steve"]);
    const choice = help?.options.find((option) => option.label === word);
    if (!help || !choice) throw new Error(`Missing ${word} in ${input}`);
    return completeCommand(input, help, choice);
  }
  expect(accept(" /op s", "Sky")).toEqual({ text: " /op Sky", caret: 8 });
  expect(accept(" /gamem", "gamemode")).toEqual({ text: " /gamemode ", caret: 11 });
  expect(accept("gamemode creaX Alex", "creative", 13)).toEqual({
    text: "gamemode creative Alex",
    caret: 18,
  });
  expect(accept("execute as St", "Steve").text).toBe("execute as Steve ");
  expect(accept("give @s stoneX[custom_name='wow']", "stone", 12).text).toBe(
    "give @s stone[custom_name='wow']",
  );
  expect(accept("kill @e[type=z,limit=1]", "zombie", 14).text).toBe("kill @e[type=zombie,limit=1]");
  expect(accept("/effect give @s minecraft:sp", "minecraft:speed").text).toBe(
    "/effect give @s minecraft:speed ",
  );
});
