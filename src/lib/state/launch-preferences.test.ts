import { beforeEach, expect, test, vi } from "vitest";
import { api, type Instance, type MemoryInfo } from "#lib/api.ts";
import { patchInstance } from "./instances.svelte.ts";
import { matchingFlags, preferencesFor } from "./launch-preferences.svelte.ts";

vi.mock("#lib/api.ts", () => ({
  api: { memoryInfo: vi.fn(), setInstanceMemory: vi.fn(), setLaunchOptions: vi.fn() },
}));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));
vi.mock("#lib/errors.ts", () => ({ describeError: () => "failed" }));
vi.mock("./instances.svelte.ts", () => ({ patchInstance: vi.fn() }));

const info = { total: 8192, max: 6144, recommended: 3072 };
const target = { id: "sky", createdAt: "initial" };
const instance = {
  ...target,
  maxMemoryMb: null,
  javaPath: null,
  javaArgs: "",
  autoJavaArgs: true,
} as Instance;

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.memoryInfo).mockResolvedValue(info);
  vi.mocked(api.setInstanceMemory).mockImplementation(async (_, maxMemoryMb) => ({
    ...instance,
    maxMemoryMb,
  }));
  vi.mocked(api.setLaunchOptions).mockImplementation(
    async (_, autoJavaArgs, javaArgs, javaPath) => ({
      ...instance,
      autoJavaArgs,
      javaArgs,
      javaPath,
    }),
  );
});

test("a late memory query cannot replace a newer recommendation", async () => {
  const state = preferencesFor(instance);
  const old = Promise.withResolvers<MemoryInfo>();
  vi.mocked(api.memoryInfo).mockReturnValueOnce(old.promise);
  const loading = state.loadMemory();
  await state.loadMemory();
  old.reject(new Error("previous version"));
  await loading;
  expect(state.info).toEqual(info);
  expect(state.memoryError).toBe("");
});

test("the filter matches complete VM options independently of a pending save", () => {
  expect(matchingFlags("  usezgc ")).toEqual(["zgc"]);
  expect(matchingFlags("nothing here")).toEqual([]);
  expect(matchingFlags("")).toContain("g1");
});

test("retry recovers an unavailable recommendation", async () => {
  const state = preferencesFor(instance);
  vi.mocked(api.memoryInfo).mockRejectedValueOnce(new Error("busy"));
  await state.loadMemory();
  expect(state.memoryError).toBe("failed");
  await state.retryMemory();
  expect(state.memoryError).toBe("");
  expect(state.info).toEqual(info);
  expect(api.setInstanceMemory).not.toHaveBeenCalled();
});

test.each([null, 4096])(
  "retry writes the requested memory value %s after rollback",
  async (amount) => {
    const previous = amount === null ? 2048 : null;
    const state = preferencesFor({ ...instance, maxMemoryMb: previous });
    await state.loadMemory();
    vi.mocked(api.setInstanceMemory).mockRejectedValueOnce(new Error("busy"));
    await state.saveMemory(amount);
    expect(state.manual).toBe(previous);
    expect(state.memoryError).toBe("failed");
    expect(patchInstance).not.toHaveBeenCalled();
    await state.retryMemory();
    expect(state.manual).toBe(amount);
    expect(state.memoryError).toBe("");
    expect(api.memoryInfo).toHaveBeenCalledTimes(1);
    expect(patchInstance).toHaveBeenCalledWith(target, { maxMemoryMb: amount });
  },
);

test("returning to a saving tab keeps the draft and writes only the latest settings next", async () => {
  const state = preferencesFor(instance);
  const first = Promise.withResolvers<Instance>();
  vi.mocked(api.setLaunchOptions).mockReturnValueOnce(first.promise);
  state.autoJavaArgs = false;
  const pending = state.save();
  state.javaArgs = "-Xmx2G";
  await state.save();
  await state.setPath("C:/Program Files/Java/java.exe");
  expect(preferencesFor(instance)).toBe(state);
  expect(preferencesFor({ ...instance, id: "other" })).not.toBe(state);
  expect(api.setLaunchOptions).toHaveBeenCalledTimes(1);
  await state.saveMemory(4096);
  expect(preferencesFor(instance)).toBe(state);
  first.reject(new Error("busy"));
  await pending;
  expect(api.setLaunchOptions).toHaveBeenCalledTimes(2);
  expect(state.error).toBe("");
  expect(patchInstance).toHaveBeenLastCalledWith(target, {
    autoJavaArgs: false,
    javaArgs: "-Xmx2G",
    javaPath: state.javaPath,
  });
  expect(preferencesFor(instance)).not.toBe(state);
});

test("saving drafts belong to one installation even when a folder name is reused", async () => {
  const original = { ...instance, createdAt: "first" };
  const replacement = { ...instance, createdAt: "second" };
  const first = Promise.withResolvers<Instance>();
  const next = Promise.withResolvers<Instance>();
  vi.mocked(api.setLaunchOptions)
    .mockReturnValueOnce(first.promise)
    .mockReturnValueOnce(next.promise);
  const old = preferencesFor(original);
  const saving = old.setPath("old/java.exe");
  const current = preferencesFor(replacement);
  expect(current).not.toBe(old);
  expect(current.javaPath).toBeNull();
  const later = current.setPath("new/java.exe");
  first.resolve({ ...original, javaPath: old.javaPath });
  await saving;
  expect(preferencesFor(replacement)).toBe(current);
  next.resolve({ ...replacement, javaPath: current.javaPath });
  await later;
  expect(preferencesFor(replacement)).not.toBe(current);
});

test("the Java path remains in the form until retry succeeds", async () => {
  const state = preferencesFor(instance);
  vi.mocked(api.setLaunchOptions).mockRejectedValueOnce(new Error("busy"));
  await state.setPath("D:/jdk/javaw.exe");
  expect(state.error).toBe("failed");
  expect(patchInstance).not.toHaveBeenCalled();
  await state.retry();
  expect(api.setLaunchOptions).toHaveBeenLastCalledWith(target, true, "", "D:/jdk/javaw.exe");
  expect(state.error).toBe("");
});
