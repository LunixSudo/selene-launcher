import { Channel, invoke } from "@tauri-apps/api/core";
import { assert, beforeEach, expect, test, vi } from "vitest";
import type { CopyProgress, ExternalInstance, InstanceMeasurement } from "#lib/api.ts";
import { LANGUAGES, setLocale, t } from "#lib/i18n/index.svelte.ts";
import { ExternalImports } from "./external-imports.svelte.ts";

type Update = CopyProgress | InstanceMeasurement;
const callbacks = vi.hoisted((): ((event: Update) => void)[] => []);
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
  Channel: class {
    constructor(callback: (event: Update) => void) {
      callbacks.push(callback);
    }
  },
}));

const first: ExternalInstance = {
  id: "one",
  name: "Survival",
  launcher: "Prism Launcher",
  version: "1.21.1",
  loader: { loader: "fabric", version: "0.16.0" },
  imported: false,
  shared: false,
};
const second = {
  ...first,
  id: "two",
  launcher: "Lunar Client",
  loader: { loader: "fabric", version: "" },
  shared: true,
} satisfies ExternalInstance;
const previous = { ...first, id: "three", imported: true };
const inventory = { worlds: 3, mods: 15, bytes: 42, removable: true };
const local = { id: "local-one", createdAt: "2026-03-16T19:50:00Z" };
const command = vi.mocked(invoke);

function update(index: number, event: Update) {
  const callback = callbacks[index];
  assert.isDefined(callback);
  callback(event);
}

beforeEach(() => {
  command.mockReset();
  callbacks.length = 0;
});

test("closing and reopening the dialog invalidates an earlier scan", async () => {
  const transfer = new ExternalImports(vi.fn());
  const slow = Promise.withResolvers<unknown>();
  const fresh = Promise.withResolvers<unknown>();
  command
    .mockReturnValueOnce(slow.promise)
    .mockResolvedValueOnce(undefined)
    .mockReturnValueOnce(fresh.promise);
  const original = transfer.scan();
  expect(command).toHaveBeenCalledWith("discover_instances", { onMeasure: expect.any(Channel) });
  expect(transfer.open).toBe(true);
  transfer.open = false;
  expect(command).toHaveBeenLastCalledWith("stop_instance_scan");
  update(0, { id: first.id, inventory });
  expect(transfer.inventories.size).toBe(0);
  const reopened = transfer.scan();
  await transfer.scan();
  slow.resolve({ instances: [first], skipped: 5 });
  await original;
  expect(transfer.scanning).toBe(true);
  expect(transfer.items).toEqual([]);
  expect(command).toHaveBeenCalledTimes(3);
  fresh.resolve({ instances: [second], skipped: 1 });
  await reopened;
  update(0, { id: second.id, inventory });
  expect(transfer.inventories.size).toBe(0);
  expect(transfer.scanning).toBe(false);
  expect(transfer.items).toEqual([second]);
  expect(transfer.skipped).toBe(1);
});

test("closing stops pending disk measurements once even if cancellation fails", async () => {
  const transfer = new ExternalImports(vi.fn());
  command
    .mockResolvedValueOnce({ instances: [first, second], skipped: 0 })
    .mockRejectedValueOnce(new Error("private details"));
  await transfer.scan();
  update(0, { id: first.id, inventory });
  transfer.open = false;
  transfer.open = false;
  expect(command).toHaveBeenCalledTimes(2);
  expect(command).toHaveBeenLastCalledWith("stop_instance_scan");
  update(0, { id: second.id, inventory });
  expect(transfer.inventories.has(second.id)).toBe(false);
  expect(transfer.scanError).toBeNull();
});

test("a completed scan needs no stop command, including unavailable measurements", async () => {
  const transfer = new ExternalImports(vi.fn());
  command.mockResolvedValueOnce({ instances: [first, second], skipped: 0 });
  await transfer.scan();
  update(0, { id: first.id, inventory });
  update(0, { id: second.id, inventory: null });
  transfer.open = false;
  expect(command).toHaveBeenCalledTimes(1);
});

test("measurements can precede discovery and selected sizes never report partial totals", async () => {
  const transfer = new ExternalImports(vi.fn());
  const listing = Promise.withResolvers<unknown>();
  command.mockReturnValueOnce(listing.promise);
  const scan = transfer.scan();
  update(0, { id: first.id, inventory });
  listing.resolve({ instances: [first, second], skipped: 0 });
  await scan;
  expect(transfer.inventories.get(first.id)).toEqual(inventory);
  transfer.selectAll(true);
  expect(transfer.selectedBytes).toBeNull();
  update(0, { id: second.id, inventory: null });
  expect(transfer.selectedBytes).toBeNull();
  transfer.selected.delete(second.id);
  expect(transfer.selectedBytes).toBe(42);
  command.mockResolvedValueOnce({ instances: [second, first], skipped: 0 });
  await transfer.scan();
  update(0, { id: first.id, inventory });
  expect(transfer.selectedBytes).toBeNull();
  update(1, { id: first.id, inventory: { ...inventory, bytes: 17 } });
  update(1, { id: second.id, inventory });
  transfer.selectAll(true);
  expect(transfer.selectedBytes).toBe(59);
});

test("all new profiles start selected but copying waits for the button and respects exclusions", async () => {
  const transfer = new ExternalImports(vi.fn());
  const pending = Promise.withResolvers<unknown>();
  command
    .mockResolvedValueOnce({ instances: [first, second], skipped: 0 })
    .mockReturnValueOnce(pending.promise);
  await transfer.scan();
  update(0, { id: first.id, inventory });
  expect([...transfer.selected]).toEqual(["one", "two"]);
  expect(command).toHaveBeenCalledTimes(1);
  transfer.selected.delete(second.id);
  await transfer.copy(second.id);
  expect(command).toHaveBeenCalledTimes(1);
  const batch = transfer.copy();
  update(1, { bytesCopied: 42, totalBytes: 42, verifying: false });
  expect(transfer.progress?.verifying).toBe(false);
  update(1, { bytesCopied: 3, totalBytes: 42, verifying: true });
  expect(transfer.progress?.verifying).toBe(true);
  expect(transfer.progress?.bytesCopied).toBe(3);
  expect(transfer.canRecycle(first)).toBe(false);
  pending.resolve({ ...local, name: "Survival (Prism Launcher)" });
  await batch;
  expect(transfer.copied.get(first.id)?.name).toBe("Survival (Prism Launcher)");
  expect(command).toHaveBeenCalledTimes(2);
  expect(transfer.canRecycle(first)).toBe(true);
  expect(transfer.copied.has(second.id)).toBe(false);
});

test("rescans preserve manual choices while a new opening selects all new instances", async () => {
  const transfer = new ExternalImports(vi.fn());
  command.mockResolvedValueOnce({ instances: [first, second, previous], skipped: 0 });
  await transfer.scan();
  expect(transfer.items).toEqual([first, second]);
  expect([...transfer.selected]).toEqual(["one", "two"]);
  transfer.selected.delete(second.id);
  const next = [first, second, { ...previous, imported: false }];
  command.mockResolvedValueOnce({ instances: next, skipped: 0 });
  await transfer.scan();
  expect([...transfer.selected]).toEqual(["one"]);
  command.mockResolvedValueOnce(undefined);
  transfer.open = false;
  command.mockResolvedValueOnce({ instances: next, skipped: 0 });
  await transfer.scan();
  expect([...transfer.selected]).toEqual(["one", "two", "three"]);
  transfer.selectAll(false);
  await transfer.copy();
  expect(command).toHaveBeenCalledTimes(4);
});

test("a rescan keeps the previous list in place but locks actions until the new list arrives", async () => {
  const transfer = new ExternalImports(vi.fn());
  const refresh = Promise.withResolvers<unknown>();
  command
    .mockResolvedValueOnce({ instances: [first, second], skipped: 0 })
    .mockReturnValueOnce(refresh.promise);
  await transfer.scan();
  update(0, { id: first.id, inventory });
  const pending = transfer.scan();
  update(1, { id: first.id, inventory: { ...inventory, bytes: 77 } });
  expect(transfer.scanning).toBe(true);
  expect(transfer.items).toEqual([first, second]);
  expect(transfer.inventories.get(first.id)?.bytes).toBe(42);
  transfer.selectAll(false);
  await transfer.copy();
  expect(command).toHaveBeenCalledTimes(2);
  refresh.resolve({ instances: [first], skipped: 0 });
  await pending;
  expect(transfer.items).toEqual([first]);
  expect(transfer.selectedBytes).toBe(77);
});

test("a completed empty list stays visible while refreshing, including an empty retry", async () => {
  const transfer = new ExternalImports(vi.fn());
  const next = Promise.withResolvers<unknown>();
  command.mockResolvedValueOnce({ instances: [], skipped: 0 }).mockReturnValueOnce(next.promise);
  const firstScan = transfer.scan();
  expect(transfer.loading).toBe(true);
  await firstScan;
  const rescan = transfer.scan();
  expect(transfer.scanning).toBe(true);
  expect(transfer.loading).toBe(false);
  next.resolve({ instances: [], skipped: 0 });
  await rescan;
  expect(transfer.items).toEqual([]);
  expect(transfer.scanning).toBe(false);
});

test("an initial failure or empty listing still selects the first available results", async () => {
  const transfer = new ExternalImports(vi.fn());
  command
    .mockRejectedValueOnce({ kind: "io", message: "private details" })
    .mockResolvedValueOnce({ instances: [previous], skipped: 0 })
    .mockResolvedValueOnce({ instances: [first, second], skipped: 0 })
    .mockResolvedValueOnce({ instances: [first, second], skipped: 0 });
  await transfer.scan();
  expect(transfer.scanError).toBe("io");
  await transfer.scan();
  expect(transfer.items).toEqual([]);
  await transfer.scan();
  expect([...transfer.selected]).toEqual(["one", "two"]);
  transfer.selectAll(false);
  await transfer.scan();
  expect(transfer.selected.size).toBe(0);
});

test("hidden imports cannot supply measurements or make a finished scan appear pending", async () => {
  const transfer = new ExternalImports(vi.fn());
  const listing = Promise.withResolvers<unknown>();
  command.mockReturnValueOnce(listing.promise);
  const scan = transfer.scan();
  update(0, { id: previous.id, inventory });
  listing.resolve({ instances: [first, previous], skipped: 0 });
  await scan;
  expect(transfer.items).toEqual([first]);
  expect(transfer.inventories.size).toBe(0);
  update(0, { id: first.id, inventory });
  update(0, { id: previous.id, inventory });
  expect([...transfer.inventories.keys()]).toEqual([first.id]);
  transfer.open = false;
  expect(command).toHaveBeenCalledTimes(1);
});

test("a newly copied row remains actionable only until the next scan", async () => {
  const transfer = new ExternalImports(vi.fn());
  command
    .mockResolvedValueOnce({ instances: [first, second], skipped: 0 })
    .mockResolvedValueOnce(local)
    .mockResolvedValueOnce({ instances: [{ ...first, imported: true }, second], skipped: 0 });
  await transfer.scan();
  update(0, { id: first.id, inventory });
  await transfer.copy(first.id);
  expect(transfer.items).toEqual([first, second]);
  expect(transfer.canRecycle(first)).toBe(true);
  await transfer.scan();
  expect(transfer.items).toEqual([second]);
  expect(transfer.copied.size).toBe(0);
  expect(transfer.canRecycle(first)).toBe(false);
  expect([...transfer.selected]).toEqual([second.id]);
});

test("a failed scan hides stale choices and exposes only the localized error kind", async () => {
  const transfer = new ExternalImports(vi.fn());
  command.mockResolvedValueOnce({ instances: [first], skipped: 0 });
  await transfer.scan();
  transfer.selectAll(true);
  command.mockRejectedValueOnce({ kind: "io", message: "private details" });
  await transfer.scan();
  expect(transfer.scanError).toBe("io");
  expect(transfer.items).toEqual([]);
  await transfer.copy();
  expect(command).toHaveBeenCalledTimes(2);
  command.mockResolvedValueOnce({ instances: [], skipped: 3 });
  await transfer.scan();
  expect(transfer.scanError).toBeNull();
  expect(transfer.selected.size).toBe(0);
  expect(transfer.skipped).toBe(3);
});

test("copies one source at a time, ignores late progress and retries a single failed item", async () => {
  const add = vi.fn();
  const transfer = new ExternalImports(add);
  const a = Promise.withResolvers<unknown>();
  const b = Promise.withResolvers<unknown>();
  command
    .mockResolvedValueOnce({ instances: [first, previous, second], skipped: 0 })
    .mockReturnValueOnce(a.promise)
    .mockReturnValueOnce(b.promise);
  await transfer.scan();
  transfer.selectAll(true);
  const batch = transfer.copy();
  await transfer.copy();
  await transfer.scan();
  expect(command).toHaveBeenCalledTimes(2);
  expect(command).toHaveBeenLastCalledWith("import_external_instance", {
    id: first.id,
    onProgress: expect.any(Channel),
  });
  expect(transfer.current).toEqual({ item: first, number: 1, total: 2 });
  const start = { bytesCopied: 11, totalBytes: 40, verifying: false };
  update(1, start);
  expect(transfer.progress).toEqual(start);
  a.reject({ kind: "diskFull", message: "private details" });
  await Promise.resolve();
  expect(transfer.current).toEqual({ item: second, number: 2, total: 2 });
  expect(transfer.progress).toBeNull();
  expect(command).toHaveBeenLastCalledWith("import_external_instance", {
    id: second.id,
    onProgress: expect.any(Channel),
  });
  const next = { bytesCopied: 3, totalBytes: 9, verifying: true };
  update(2, next);
  update(1, start);
  expect(transfer.progress).toEqual(next);
  const saved = { id: "local-two" };
  b.resolve(saved);
  await batch;
  expect(transfer.current).toBeNull();
  expect(transfer.progress).toBeNull();
  expect(add).toHaveBeenCalledExactlyOnceWith(saved);
  expect([...transfer.failures]).toEqual([[first.id, "diskFull"]]);
  expect([...transfer.selected]).toEqual([first.id]);
  expect(transfer.available).toEqual([first]);
  await transfer.copy(second.id);
  await transfer.copy(previous.id);
  expect(command).toHaveBeenCalledTimes(3);

  transfer.selectAll(false);
  await transfer.copy(first.id);
  expect(command).toHaveBeenCalledTimes(3);
  transfer.selected.add(first.id);
  command.mockResolvedValueOnce({ id: "local-one" });
  const retry = transfer.copy(first.id);
  update(1, start);
  expect(transfer.progress).toBeNull();
  await retry;
  expect(transfer.failures.size).toBe(0);
  expect(transfer.copied.size).toBe(2);
  expect(add).toHaveBeenCalledTimes(2);
  expect(transfer.available).toEqual([]);
});

test("stale sources require a new scan instead of repeatedly copying the old ID", async () => {
  const transfer = new ExternalImports(vi.fn());
  command
    .mockResolvedValueOnce({ instances: [first], skipped: 0 })
    .mockRejectedValueOnce({ kind: "contentChanged", message: "duplicate" });
  await transfer.scan();
  transfer.selectAll(true);
  await transfer.copy();
  expect(transfer.selected.size).toBe(0);
  expect(transfer.canCopy(first)).toBe(false);
  await transfer.copy(first.id);
  expect(command).toHaveBeenCalledTimes(2);
  command.mockResolvedValueOnce({ instances: [{ ...first, imported: true }], skipped: 0 });
  await transfer.scan();
  expect(transfer.failures.size).toBe(0);
  expect(transfer.available).toEqual([]);
});

test("a world still open in Minecraft can be retried without another scan", async () => {
  const transfer = new ExternalImports(vi.fn());
  command
    .mockResolvedValueOnce({ instances: [first], skipped: 0 })
    .mockRejectedValueOnce({ kind: "saveChanged", message: "private details" })
    .mockResolvedValueOnce({ id: "local-one" });
  await transfer.scan();
  transfer.selectAll(true);
  await transfer.copy();
  expect(transfer.failures.get(first.id)).toBe("saveChanged");
  expect(transfer.canCopy(first)).toBe(true);
  await transfer.copy(first.id);
  expect(transfer.copied.has(first.id)).toBe(true);
  expect(transfer.failures.size).toBe(0);
});

test("previous imports, failed copies, shared worlds and incomplete inventories cannot be removed", async () => {
  const transfer = new ExternalImports(vi.fn());
  const failed = { ...first, id: "failed" };
  command
    .mockResolvedValueOnce({ instances: [first, second, previous, failed], skipped: 0 })
    .mockResolvedValueOnce(local)
    .mockResolvedValueOnce({ ...local, id: "local-two" })
    .mockRejectedValueOnce({ kind: "io", message: "private details" });
  await transfer.scan();
  for (const item of [second, previous, failed]) update(0, { id: item.id, inventory });
  expect(transfer.items).not.toContainEqual(previous);
  transfer.selectAll(true);
  await transfer.copy();
  for (const item of transfer.items) {
    transfer.requestRemoval(item);
    expect(transfer.removal).toBeNull();
  }
  update(0, { id: first.id, inventory: null });
  expect(transfer.canRecycle(first)).toBe(false);
  update(0, { id: first.id, inventory: { ...inventory, removable: false } });
  expect(transfer.canRecycle(first)).toBe(false);
  await transfer.confirmRemoval();
  expect(command).toHaveBeenCalledTimes(4);
});

test("recycling requires explicit confirmation for the exact copied instance and fresh measurements", async () => {
  const transfer = new ExternalImports(vi.fn());
  const recycle = Promise.withResolvers<void>();
  command
    .mockResolvedValueOnce({ instances: [first], skipped: 0 })
    .mockResolvedValueOnce(local)
    .mockReturnValueOnce(recycle.promise);
  await transfer.scan();
  update(0, { id: first.id, inventory });
  transfer.requestRemoval(first);
  expect(transfer.removal).toBeNull();
  transfer.selectAll(true);
  await transfer.copy();
  expect(transfer.canRecycle(first)).toBe(true);
  transfer.requestRemoval(first);
  expect(transfer.removal).toEqual({ item: first, local });
  transfer.cancelRemoval();
  await transfer.confirmRemoval();
  expect(command).toHaveBeenCalledTimes(2);
  transfer.requestRemoval(first);
  update(0, { id: first.id, inventory: null });
  await transfer.confirmRemoval();
  expect(command).toHaveBeenCalledTimes(2);
  update(0, { id: first.id, inventory });
  transfer.requestRemoval(first);
  const pending = transfer.confirmRemoval();
  await transfer.confirmRemoval();
  await transfer.scan();
  transfer.open = false;
  expect(transfer.open).toBe(true);
  expect(command).toHaveBeenCalledTimes(3);
  expect(command).toHaveBeenLastCalledWith("recycle_external_instance", {
    sourceId: first.id,
    ...local,
    onProgress: expect.any(Channel),
  });
  const verifying = { bytesCopied: 1, totalBytes: 42, verifying: true };
  update(2, verifying);
  expect(transfer.progress).toEqual(verifying);
  expect(transfer.recycled.size).toBe(0);
  recycle.resolve();
  await pending;
  update(2, verifying);
  expect(transfer.progress).toBeNull();
  expect(transfer.recycled.has(first.id)).toBe(true);
  expect(transfer.canRecycle(first)).toBe(false);
  expect(transfer.canCopy(first)).toBe(false);
});

test("failed removal preserves the local copy and never authorizes another attempt on its own", async () => {
  const add = vi.fn();
  const transfer = new ExternalImports(add);
  command
    .mockResolvedValueOnce({ instances: [first], skipped: 0 })
    .mockResolvedValueOnce(local)
    .mockRejectedValueOnce({ kind: "contentChanged", message: "private details" });
  await transfer.scan();
  transfer.selectAll(true);
  await transfer.copy();
  update(0, { id: first.id, inventory });
  transfer.requestRemoval(first);
  await transfer.confirmRemoval();
  expect(transfer.recycleFailures.has(first.id)).toBe(true);
  expect(transfer.copied.get(first.id)).toEqual(local);
  expect(transfer.recycled.size).toBe(0);
  await transfer.copy(first.id);
  await transfer.confirmRemoval();
  expect(command).toHaveBeenCalledTimes(3);
  expect(add).toHaveBeenCalledExactlyOnceWith(local);
  transfer.requestRemoval(first);
  transfer.open = false;
  command.mockResolvedValueOnce({ instances: [{ ...first, imported: true }], skipped: 0 });
  await transfer.scan();
  update(3, { id: first.id, inventory });
  await transfer.confirmRemoval();
  expect(transfer.items).toEqual([]);
  expect(transfer.canRecycle(first)).toBe(false);
  expect(command).toHaveBeenCalledTimes(4);
});

test("the source, loader and copy progress are localized in every language", async () => {
  for (const { value } of LANGUAGES) {
    await setLocale(value);
    expect(t("externalImport.busy")).toContain("Minecraft");
    expect(t("externalImport.sources", { launchers: first.launcher })).toContain(first.launcher);
    expect(t("externalImport.automatic", { loader: "Fabric" })).toContain("Fabric");
    const counts = t("externalImport.inventory", { worlds: 3, mods: 15 });
    expect(counts).toContain("3");
    expect(counts).toContain("15");
    expect(t("externalImport.selected", { size: "1 GB" })).toContain("1 GB");
    const warning = t("externalImport.removeHint", { launcher: first.launcher });
    expect(warning).toContain(first.launcher);
    expect(warning).toContain("Minecraft");
    expect(warning).toContain("Selene");
    expect(t("externalImport.retained", { launcher: first.launcher })).toContain(first.launcher);
    expect(t("externalImport.recycleFailed")).toContain("Selene");
    for (const phase of ["copying", "verifying"] as const) {
      const progress = t(`externalImport.${phase}`, { number: 2, total: 17 });
      expect(progress).toContain("2");
      expect(progress).toContain("17");
    }
    for (const key of ["skipped", "added", "failed"] as const) {
      expect(t(`externalImport.${key}`, { count: 6 })).toContain("6");
    }
  }
});
