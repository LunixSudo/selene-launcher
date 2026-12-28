import { invoke } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { beforeEach, expect, test, vi } from "vitest";
import type { Instance } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { LANGUAGES, setLocale, t } from "#lib/i18n/index.svelte.ts";
import { session } from "./accounts.svelte.ts";
import { cancelStart, filesBusy, library, play, prepare } from "./instances.svelte.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: vi.fn() }));
vi.mock("#lib/notify.ts", () => ({ notify: vi.fn() }));
vi.mock("./settings.svelte", () => ({ settings: {} }));
vi.mock("./accounts.svelte", () => ({
  session: { active: "alex", changing: false },
  signInToPlay: vi.fn(),
}));

const game: Instance = {
  id: "sky",
  name: "Sky",
  createdAt: "2026-12-27T00:00:00Z",
  version: "1.7.2",
  loader: { loader: "forge", version: "10.12.2.1151" },
  lastPlayed: null,
  maxMemoryMb: null,
  icon: null,
  cover: null,
  playSeconds: 0,
  autoJavaArgs: true,
  javaArgs: "",
  javaPath: null,
  group: null,
  pack: null,
};
const missing = { kind: "legacyJavaFixer", message: "private details" };
const disabled = { kind: "legacyJavaFixerDisabled", message: "private details" };
const command = vi.mocked(invoke);
const prompt = vi.mocked(ask);

beforeEach(() => {
  vi.resetAllMocks();
  library.instances = [game];
  library.launches.clear();
  session.active = "alex";
  session.changing = false;
});

test("one approval retries the same world once and belongs only to that launch", async () => {
  const approval = Promise.withResolvers<boolean>();
  prompt.mockReturnValueOnce(approval.promise);
  command.mockRejectedValueOnce(missing).mockResolvedValueOnce(undefined);
  const starting = play(game.id, null, "island");
  await Promise.resolve();
  expect(filesBusy(game.id)).toBe(true);
  await play(game.id);
  expect(prompt).toHaveBeenCalledExactlyOnceWith(
    expect.stringContaining("LegacyJavaFixer 1.0"),
    expect.objectContaining({
      title: game.name,
      okLabel: t("project.install"),
      cancelLabel: t("create.cancel"),
    }),
  );
  expect(command).toHaveBeenCalledOnce();
  approval.resolve(true);
  await starting;
  const args = { id: game.id, server: null, world: "island" };
  expect(command.mock.calls).toEqual([
    ["launch_instance", args],
    ["launch_instance", { ...args, legacyFixerFor: game.createdAt }],
  ]);
  library.launches.delete(game.id);
  await play(game.id);
  expect(command.mock.calls[2]).toEqual(["launch_instance", { ...args, world: null }]);
});

test("declining the fix restores Play without reporting a failure", async () => {
  prompt.mockResolvedValueOnce(false);
  command.mockRejectedValueOnce(missing);
  await play(game.id);
  expect(prompt).toHaveBeenCalledOnce();
  expect(command).toHaveBeenCalledOnce();
  expect(library.launches.has(game.id)).toBe(false);
  expect(filesBusy(game.id)).toBe(false);
});

test("a late Forge error cannot reopen a cancelled launch", async () => {
  const result = Promise.withResolvers<void>();
  command.mockReturnValueOnce(result.promise).mockResolvedValueOnce(undefined);
  const starting = play(game.id);
  await cancelStart(game.id);
  result.reject(missing);
  await starting;
  expect(command).toHaveBeenLastCalledWith("cancel_launch", { id: game.id });
  expect(prompt).not.toHaveBeenCalled();
  expect(library.launches.has(game.id)).toBe(false);
});

test("a failed native dialog cannot grant permission", async () => {
  prompt.mockRejectedValueOnce(new Error("dialog closed"));
  command.mockRejectedValueOnce(missing);
  await play(game.id);
  expect(command).toHaveBeenCalledOnce();
  expect(library.launches.get(game.id)).toMatchObject({
    status: "failed",
    error: { kind: "core" },
  });
  expect(filesBusy(game.id)).toBe(false);
});

test.each(["cancel", "account", "switching", "removed", "replaced", "version", "loader", "build"])(
  "approval is discarded if the launch changes while the dialog is open (%s)",
  async (change) => {
    const approval = Promise.withResolvers<boolean>();
    prompt.mockReturnValueOnce(approval.promise);
    command.mockRejectedValueOnce(missing);
    const starting = play(game.id);
    await Promise.resolve();
    expect(prompt).toHaveBeenCalledOnce();
    if (change === "cancel") await cancelStart(game.id);
    if (change === "account") session.active = "sam";
    if (change === "switching") session.changing = true;
    if (change === "removed") library.instances = [];
    if (change === "replaced") library.instances = [{ ...game, createdAt: "new" }];
    if (change === "version") library.instances = [{ ...game, version: "1.7.10" }];
    if (change === "loader") library.instances = [{ ...game, loader: null }];
    if (change === "build")
      library.instances = [{ ...game, loader: { loader: "forge", version: "other" } }];
    approval.resolve(true);
    await starting;
    expect(command).toHaveBeenCalledOnce();
    expect(library.launches.has(game.id)).toBe(false);
    expect(filesBusy(game.id)).toBe(false);
  },
);

test("the dialog cannot overwrite a newer launch", async () => {
  command.mockRejectedValueOnce(missing);
  prompt.mockImplementationOnce(async () => {
    library.setLaunch(game.id, { status: "running", since: 500 });
    return true;
  });
  await play(game.id);
  expect(command).toHaveBeenCalledOnce();
  expect(library.launches.get(game.id)?.status).toBe("running");
});

test("a failed retry keeps the original server and never prompts twice", async () => {
  prompt.mockResolvedValue(true);
  command.mockRejectedValue(missing);
  await play(game.id, "example.org");
  expect(prompt).toHaveBeenCalledOnce();
  expect(command).toHaveBeenCalledTimes(2);
  expect(command).toHaveBeenLastCalledWith("launch_instance", {
    id: game.id,
    world: null,
    server: "example.org",
    legacyFixerFor: game.createdAt,
  });
  expect(library.launches.get(game.id)).toMatchObject({
    status: "failed",
    server: "example.org",
    error: missing,
  });
});

test("background downloads, other games and disabled files never prompt", async () => {
  command.mockRejectedValue(missing);
  await prepare(game.id);
  library.instances = [{ ...game, version: "1.7.10" }];
  await play(game.id);
  library.instances = [{ ...game, loader: null }];
  await play(game.id);
  library.instances = [game];
  command.mockRejectedValueOnce({ ...missing, instanceId: "other" });
  await play(game.id);
  command.mockRejectedValueOnce(disabled);
  await play(game.id);
  expect(library.launches.get(game.id)).toMatchObject({ status: "failed", error: disabled });
  expect(command).toHaveBeenCalledTimes(5);
  expect(prompt).not.toHaveBeenCalled();
});

test("all languages explain both the Java requirement and the existing file", async () => {
  for (const { value } of LANGUAGES) {
    await setLocale(value);
    expect(describeError(missing)).toContain("LegacyJavaFixer 1.0");
    expect(describeError(missing)).toContain("1.7.2");
    expect(describeError(missing)).toContain("Java 8");
    expect(t("instances.installLegacyJavaFixer")).toContain("Forge");
    expect(describeError(disabled)).toContain("LegacyJavaFixer");
    expect(describeError(disabled)).toContain("mods");
  }
});
