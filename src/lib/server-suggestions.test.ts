import { expect, test } from "vitest";
import { completeCommand } from "./server-console.ts";
import { remoteCommand, serverOptions } from "./server-suggestions.ts";

test("the server receives just the prefix before the caret with meaningful spaces", () => {
  expect(remoteCommand("    /lp group   hidden", 14)).toBe("lp group ");
  expect(remoteCommand("//brush   ", 10)).toBe("/brush   ");
  expect(remoteCommand("   /", 4)).toBe("");
  expect(remoteCommand("say\nlist", 8)).toBeUndefined();
  expect(remoteCommand("я".repeat(2048), 2048)).toHaveLength(2048);
  expect(remoteCommand("я".repeat(2049), 2049)).toBeUndefined();
});

test("Tab replaces one token, preserves the suffix and accepts each visible suggestion once", () => {
  const draft = " /lp verxx next";
  const help = serverOptions(draft, 8, ["verbose", "verbose", "", "hi\nthere", "m"]);
  expect(help.options.map((o) => o.label)).toEqual(["verbose", "m"]);
  expect(help.prefix).toBe("ver");
  const candidate = help.options[0];
  expect(candidate).toBeDefined();
  if (candidate)
    expect(completeCommand(draft, help, candidate)).toEqual({
      text: " /lp verbose next",
      caret: 12,
    });
});

test("root completions keep one leading slash or two for brush commands", () => {
  expect(serverOptions(" /luc", 5, ["luckperms"]).from).toBe(2);
  expect(serverOptions("//bru", 5, ["/brush"]).from).toBe(1);
  expect(serverOptions("lp ", 3, ["user", "verbose"]).from).toBe(3);
  expect(serverOptions("  lp ", 5, ["user", "verbose"]).prefix).toBe("");
});

test("only sends well-formed single-line prefixes, even when the caret splits an emoji", () => {
  for (const draft of ["\nhelp", "/\tlist", "lp\u2028group", "\u2029stop", "\ud800", "\udc00"])
    expect(remoteCommand(draft, draft.length)).toBeUndefined();
  expect(remoteCommand("🌙test", 1)).toBeUndefined();
  expect(remoteCommand("🌙test", 2)).toBe("🌙");
  expect(remoteCommand("help\nhidden", 4)).toBe("help");
  for (const caret of [-1, 0.5, 5, Number.NaN])
    expect(remoteCommand("help", caret)).toBeUndefined();
  const labels = ["ok", "bad\u2029label", "\udfff", "🌙"];
  expect(serverOptions("say ", 4, labels).options.map((o) => o.label)).toEqual(["ok", "🌙"]);
});
