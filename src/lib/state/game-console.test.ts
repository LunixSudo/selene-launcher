import { beforeEach, expect, test, vi } from "vitest";
import { api, type GameLog, type LogSnapshot } from "#lib/api.ts";
import { GameConsoleState } from "./game-console.svelte.ts";
import { onGameLog } from "./game-events.svelte.ts";

vi.mock("#lib/api.ts", () => ({ api: { gameLog: vi.fn() } }));
vi.mock("./game-events.svelte.ts", () => ({ onGameLog: vi.fn() }));

const detach = vi.fn(() => true);
let emit: (log: GameLog) => void;

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(onGameLog).mockImplementation((listener) => {
    emit = listener;
    return detach;
  });
});

test("merges live output with a delayed snapshot without duplicating lines", async () => {
  const snapshot = Promise.withResolvers<LogSnapshot>();
  vi.mocked(api.gameLog).mockReturnValue(snapshot.promise);
  const state = new GameConsoleState("a");
  const stop = state.connect();
  emit({ instanceId: "b", lines: [{ number: 9, text: "other game" }] });
  emit({
    instanceId: "a",
    lines: [
      { number: 7, text: "two" },
      { number: 8, text: "WARN" },
    ],
  });
  snapshot.resolve({ lines: ["one", "two"], end: 8 });
  await snapshot.promise;
  expect(state.groups.map((group) => group.text)).toEqual(["one\ntwo", "WARN"]);
  emit({
    instanceId: "a",
    lines: [
      { number: 8, text: "WARN" },
      { number: 9, text: "ERROR" },
    ],
  });
  expect(state.lines.map((line) => line.number)).toEqual([6, 7, 8, 9]);
  state.filter = "w";
  expect(state.visible.map((line) => line.text)).toEqual(["two", "WARN"]);
  state.filter = "";
  expect(state.lines[0].text).toBe("one");
  state.clear();
  expect(state.groups).toEqual([]);
  emit({
    instanceId: "a",
    lines: [
      { number: 9, text: "ERROR" },
      { number: 10, text: "new" },
    ],
  });
  expect(state.lines.map((line) => line.text)).toEqual(["new"]);
  stop();
  expect(detach).toHaveBeenCalledTimes(1);
});

test("a failed read leaves live output available during retry", async () => {
  const snapshot = Promise.withResolvers<LogSnapshot>();
  vi.mocked(api.gameLog)
    .mockRejectedValueOnce(new Error("offline"))
    .mockReturnValueOnce(snapshot.promise);
  const state = new GameConsoleState("a");
  const stop = state.connect();
  await Promise.resolve();
  expect(state.failed).toBe(true);
  emit({ instanceId: "a", lines: [{ number: 1, text: "live" }] });
  expect(state.lines[0].text).toBe("live");
  const retry = state.load();
  snapshot.resolve({ lines: ["first"], end: 1 });
  await retry;
  expect(state.failed).toBe(false);
  expect(state.lines.map((line) => line.text)).toEqual(["first", "live"]);
  stop();
});

test("limits the live tail even when the initial query has not returned", async () => {
  const snapshot = Promise.withResolvers<LogSnapshot>();
  vi.mocked(api.gameLog).mockReturnValue(snapshot.promise);
  const state = new GameConsoleState("a");
  const stop = state.connect();
  emit({
    instanceId: "a",
    lines: Array.from({ length: 5010 }, (_, number) => ({ number, text: String(number) })),
  });
  expect(state.lines).toHaveLength(5000);
  expect(state.lines[0].number).toBe(10);
  expect(state.groups).toHaveLength(1);
  stop();
  snapshot.resolve({ lines: ["old"], end: 5100 });
  await snapshot.promise;
  expect(state.lines).toHaveLength(5000);
});
