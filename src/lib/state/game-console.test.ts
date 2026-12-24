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

test("interleaved stderr and stdout keep the earlier error line", async () => {
  vi.mocked(api.gameLog)
    .mockResolvedValueOnce({ first: 0, end: 0, lines: [] })
    .mockResolvedValueOnce({ first: 0, end: 2, lines: ["ERROR stderr", "stdout"] });
  const state = new GameConsoleState("a");
  const stop = state.connect();
  await Promise.resolve();
  emit({ instanceId: "b", end: 3 });
  emit({ instanceId: "a", end: 2 });
  emit({ instanceId: "a", end: 1 });
  await Promise.resolve();
  emit({ instanceId: "a", end: 2 });
  expect(state.lines.map(({ text }) => text)).toEqual(["ERROR stderr", "stdout"]);
  expect(api.gameLog).toHaveBeenCalledTimes(2);
  stop();
  expect(detach).toHaveBeenCalledTimes(1);
});

test("coalesces updates while the first snapshot is in flight", async () => {
  const snapshot = Promise.withResolvers<LogSnapshot>();
  vi.mocked(api.gameLog)
    .mockReturnValueOnce(snapshot.promise)
    .mockResolvedValueOnce({ first: 6, end: 10, lines: ["WARN", "ERROR"] });
  const state = new GameConsoleState("a");
  const stop = state.connect();
  for (const end of [7, 8, 8, 9, 10]) emit({ instanceId: "a", end });
  expect(api.gameLog).toHaveBeenCalledTimes(1);
  snapshot.resolve({ first: 6, end: 8, lines: ["one", "two"] });
  await snapshot.promise;
  await Promise.resolve();
  expect(state.lines.map(({ number }) => number)).toEqual([6, 7, 8, 9]);
  expect(state.groups.map(({ text }) => text)).toEqual(["one\ntwo", "WARN", "ERROR"]);
  expect(api.gameLog).toHaveBeenLastCalledWith("a", 8);
  state.filter = "w";
  expect(state.visible.map(({ text }) => text)).toEqual(["two", "WARN"]);
  state.filter = "";
  expect(state.lines[0]?.text).toBe("one");
  stop();
});

test("an older snapshot cannot restore a cleared log over newer messages", async () => {
  const snapshot = Promise.withResolvers<LogSnapshot>();
  vi.mocked(api.gameLog)
    .mockReturnValueOnce(snapshot.promise)
    .mockResolvedValueOnce({ first: 1, end: 4, lines: ["live"] });
  const state = new GameConsoleState("a");
  const stop = state.connect();
  emit({ instanceId: "a", end: 3 });
  state.clear();
  emit({ instanceId: "a", end: 4 });
  snapshot.resolve({ first: 1, end: 3, lines: ["earlier", "cleared"] });
  await snapshot.promise;
  expect(api.gameLog).toHaveBeenLastCalledWith("a", 3);
  expect(state.lines.map(({ text }) => text)).toEqual(["live"]);
  expect(state.loading).toBe(false);
  stop();
});

test("a failed read recovers from the next update and keeps its cursor", async () => {
  vi.mocked(api.gameLog)
    .mockResolvedValueOnce({ first: 0, end: 1, lines: ["first"] })
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce({ first: 0, end: 3, lines: ["missed", "live"] });
  const state = new GameConsoleState("a");
  const stop = state.connect();
  await Promise.resolve();
  emit({ instanceId: "a", end: 2 });
  await Promise.resolve();
  expect(state.failed).toBe(true);
  emit({ instanceId: "a", end: 3 });
  await Promise.resolve();
  expect(api.gameLog).toHaveBeenLastCalledWith("a", 1);
  expect(state.failed).toBe(false);
  expect(state.lines.map(({ text }) => text)).toEqual(["first", "missed", "live"]);
  stop();
});

test("follows native retention and drops the previous run even before any output", async () => {
  const lines = Array.from({ length: 5000 }, (_, i) => String(i));
  vi.mocked(api.gameLog)
    .mockResolvedValueOnce({ first: 0, end: 5000, lines })
    .mockResolvedValueOnce({ first: 10, end: 5010, lines: Array(10).fill("next") })
    .mockResolvedValueOnce({ first: 5011, end: 5011, lines: [] })
    .mockResolvedValueOnce({ first: 5011, end: 5012, lines: ["new game"] });
  const state = new GameConsoleState("a");
  const stop = state.connect();
  await Promise.resolve();
  emit({ instanceId: "a", end: 5010 });
  await Promise.resolve();
  expect(state.lines).toHaveLength(5000);
  expect(state.lines[0]?.number).toBe(10);
  expect(state.groups).toHaveLength(1);
  emit({ instanceId: "a", end: 5011 });
  await Promise.resolve();
  expect(state.lines).toEqual([]);
  emit({ instanceId: "a", end: 5012 });
  await Promise.resolve();
  expect(state.lines.map(({ text }) => text)).toEqual(["new game"]);
  stop();
});

test("leaving the console discards a pending response", async () => {
  const snapshot = Promise.withResolvers<LogSnapshot>();
  vi.mocked(api.gameLog).mockReturnValueOnce(snapshot.promise);
  const state = new GameConsoleState("a");
  const stop = state.connect();
  stop();
  snapshot.resolve({ first: 0, end: 1, lines: ["old"] });
  await snapshot.promise;
  expect(state.lines).toEqual([]);
  expect(state.loading).toBe(false);
});
