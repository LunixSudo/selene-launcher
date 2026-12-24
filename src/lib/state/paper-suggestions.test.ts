import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { automaticPaper } from "#lib/server-suggestions.ts";
import { PaperSuggestions } from "./paper-suggestions.svelte.ts";
import { ServerOutput } from "./server-output.svelte.ts";

function consoleFor(id = "one") {
  const output = new ServerOutput();
  output.completionSession = 42;
  const suggest = vi.spyOn(output, "suggest").mockResolvedValue(["verbose"]);
  const paper = new PaperSuggestions(() => ({ id, output }));
  return { paper, output, suggest };
}

beforeEach(() => {
  vi.useFakeTimers();
  const values = new Map<string, string>();
  vi.stubGlobal("window", {
    localStorage: {
      getItem: (key: string) => values.get(key) ?? null,
      setItem: (key: string, value: string) => values.set(key, value),
      removeItem: (key: string) => values.delete(key),
    },
  });
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.useRealTimers();
});

test("manual requests need one action and never enable automatic sharing", async () => {
  const { paper, suggest } = consoleFor();
  expect(paper.automatic).toBe(false);
  paper.request("lp v private", 4, () => true);
  await vi.advanceTimersByTimeAsync(500);
  expect(suggest).not.toHaveBeenCalled();
  paper.request("/lp v private", 5);
  expect(paper.pending).toBe(true);
  paper.request("duplicate", 9);
  expect(suggest).toHaveBeenCalledExactlyOnceWith(42, "lp v");
  await vi.advanceTimersByTimeAsync(1);
  expect(paper.help?.options).toEqual([{ label: "verbose" }]);
  expect(paper.pending).toBe(false);
  expect(automaticPaper("one")).toBe(false);
});

test("the choice follows only the local server id across console and server restarts", async () => {
  const { paper, suggest } = consoleFor();
  paper.setAutomatic(true);
  expect(consoleFor().paper.automatic).toBe(true);
  expect(consoleFor("two").paper.automatic).toBe(false);
  expect(suggest).not.toHaveBeenCalled();
  paper.request("lp v", 4, () => true);
  paper.setAutomatic(false);
  await vi.advanceTimersByTimeAsync(500);
  expect(suggest).not.toHaveBeenCalled();
  expect(consoleFor().paper.automatic).toBe(false);
});

test("only the latest stable prefix is sent, without blocking Enter or local Tab", async () => {
  const { paper, suggest } = consoleFor();
  paper.setAutomatic(true);
  for (const prefix of ["l", "lp", "lp "]) {
    paper.request(prefix, prefix.length, () => true);
    await vi.advanceTimersByTimeAsync(130);
  }
  expect(suggest).not.toHaveBeenCalled();
  const result = Promise.withResolvers<string[]>();
  suggest.mockReturnValueOnce(result.promise);
  paper.request("lp v trailing", 4, () => true);
  await vi.advanceTimersByTimeAsync(250);
  expect(suggest).toHaveBeenCalledExactlyOnceWith(42, "lp v");
  expect(paper.pending).toBe(false);
  expect(paper.status).toBeUndefined();
  paper.request("lp u", 4, () => true);
  await vi.advanceTimersByTimeAsync(250);
  paper.request("lp ve", 5, () => true);
  await vi.advanceTimersByTimeAsync(250);
  expect(suggest).toHaveBeenCalledTimes(1);
  result.resolve(["stale"]);
  await vi.advanceTimersByTimeAsync(1);
  expect(suggest).toHaveBeenCalledTimes(2);
  expect(suggest).toHaveBeenLastCalledWith(42, "lp ve");
  expect(paper.help?.options).toEqual([{ label: "verbose" }]);
});

test("blur, disconnect, dismissal and empty or oversized drafts don't disclose a prefix", async () => {
  const { paper, suggest, output } = consoleFor();
  paper.setAutomatic(true);
  for (const value of ["", "/", " ", "а".repeat(2049), "a\nb"]) {
    paper.request(value, value.length, () => true);
    await vi.advanceTimersByTimeAsync(300);
  }
  paper.request("lp v", 4, () => false);
  await vi.advanceTimersByTimeAsync(300);
  paper.request("lp v", 4, () => true);
  paper.clear();
  await vi.advanceTimersByTimeAsync(300);
  paper.request("lp v", 4, () => true);
  output.completionSession = 43;
  await vi.advanceTimersByTimeAsync(300);
  expect(suggest).not.toHaveBeenCalled();
  expect(paper.active).toBe(false);
});

test("an obsolete or failed response leaves local suggestions available", async () => {
  const { paper, suggest, output } = consoleFor();
  paper.setAutomatic(true);
  const old = Promise.withResolvers<string[]>();
  suggest.mockReturnValueOnce(old.promise).mockRejectedValueOnce("busy").mockResolvedValueOnce([]);
  paper.request("lp v", 4, () => true);
  await vi.advanceTimersByTimeAsync(250);
  output.completionSession = 43;
  old.resolve(["stale"]);
  await vi.advanceTimersByTimeAsync(1);
  expect(paper.help).toBeUndefined();
  for (const value of ["lp g", "lp v"]) {
    paper.request(value, value.length, () => true);
    await vi.advanceTimersByTimeAsync(300);
    expect(paper.help).toBeUndefined();
    expect(paper.status).toBeUndefined();
  }
  expect(suggest).toHaveBeenCalledTimes(3);
});

test("storage errors keep the console in manual mode", async () => {
  vi.stubGlobal("window", undefined);
  const { paper, suggest } = consoleFor();
  paper.setAutomatic(true);
  expect(paper.automatic).toBe(false);
  paper.request("lp v", 4, () => true);
  await vi.advanceTimersByTimeAsync(300);
  expect(suggest).not.toHaveBeenCalled();
});

test("a delayed disconnect clears the waiting notice and does not leave a pending request", async () => {
  const { paper, suggest } = consoleFor();
  suggest.mockImplementationOnce(
    () => new Promise((resolve) => setTimeout(() => resolve(undefined), 200)),
  );
  paper.request("lp ", 3);
  await vi.advanceTimersByTimeAsync(150);
  expect(paper.status).toBe("paperLoading");
  await vi.advanceTimersByTimeAsync(55);
  expect(paper.status).toBeUndefined();
  expect(paper.pending).toBe(false);
  expect(paper.active).toBe(false);
});
