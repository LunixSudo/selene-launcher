import { expect, test } from "vitest";
import { CommandEdits } from "./command-edits.ts";

const draft = (text: string, start = text.length, end = start) => ({ text, start, end });

test("typing groups end at a completion, a pause or a change of position", () => {
  const edits = new CommandEdits();
  const [empty, one, two, command, c, cr, slash] = [
    draft(""),
    draft("g"),
    draft("ga"),
    draft("gamemode "),
    draft("gamemode c"),
    draft("gamemode cr"),
    draft("/gamemode cr", 1),
  ] as const;
  edits.record(empty, one, "insertText", 10);
  edits.record(one, two, "insertText", 100);
  edits.record(two, command);
  edits.record(command, c, "insertText", 210);
  edits.record(c, cr, "insertText", 2100);
  edits.record(draft(cr.text, 0), slash, "insertText", 2130);
  expect(edits.restore(slash, false)).toEqual(draft(cr.text, 0));
  expect(edits.restore(cr, false)).toEqual(c);
  expect(edits.restore(c, false)).toEqual(command);
  expect(edits.restore(command, false)).toEqual(two);
  expect(edits.restore(two, false)).toEqual(empty);
  expect(edits.restore(empty, false)).toBeUndefined();
  expect(edits.restore(empty, true)).toEqual(two);
  expect(edits.restore(two, true)).toEqual(command);
});

test("restores selection, drops redo after editing and never brings a submitted line back", () => {
  const edits = new CommandEdits();
  const before = { ...draft("effect Alex", 7, 11), direction: "backward" as const };
  const after = draft("effect Sky");
  edits.record(before, after, "insertFromPaste");
  expect(edits.restore(after, false)).toEqual(before);
  const updated = draft("effect @a");
  edits.record(before, updated);
  expect(edits.restore(updated, true)).toBeUndefined();
  expect(edits.restore(draft(""), false)).toBeUndefined();
  expect(edits.restore(updated, false)).toBeUndefined();
});

test("caps the number of undo steps for a single draft", () => {
  const edits = new CommandEdits();
  for (let i = 0; i < 75; i++) edits.record(draft(String(i)), draft(String(i + 1)));
  for (let i = 75; i > 25; i--)
    expect(edits.restore(draft(String(i)), false)).toEqual(draft(String(i - 1)));
  expect(edits.restore(draft("25"), false)).toBeUndefined();
});
