import { open } from "@tauri-apps/plugin-dialog";
import { inferModelType, loadImage } from "skinview-utils";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { api, type SavedSkin } from "#lib/api.ts";
import { Skins } from "./skins.svelte.ts";

vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("skinview-utils", () => ({
  inferModelType: vi.fn(),
  loadImage: vi.fn(),
  loadSkinToCanvas: vi.fn(),
}));
vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));
vi.mock("./accounts.svelte.ts", () => ({ activeAccount: () => undefined, loadAccounts: vi.fn() }));
vi.mock("#lib/api.ts", () => ({
  api: { savedSkins: vi.fn(), addSkin: vi.fn(), setSkinVariant: vi.fn(), removeSkin: vi.fn() },
}));

const skin = (id: string): SavedSkin => ({ id, name: id, image: id, variant: "classic" });

beforeEach(() => {
  vi.resetAllMocks();
  vi.stubGlobal("document", { createElement: vi.fn() });
  vi.mocked(api.savedSkins).mockResolvedValue([skin("one"), skin("two")]);
});
afterEach(() => {
  vi.unstubAllGlobals();
});

test("a failed library read can be retried without enabling mutations", async () => {
  const skins = new Skins();
  vi.mocked(api.savedSkins).mockRejectedValueOnce("disk");
  await skins.load();
  expect(skins.loaded).toBe(false);
  expect(skins.loadError).toBe("disk");
  await skins.add();
  expect(open).not.toHaveBeenCalled();
  await skins.load();
  expect(skins.canWrite).toBe(true);
  expect(skins.library).toHaveLength(2);
  expect(skins.loadError).toBe("");
});

test("model detection stays with the imported file even after another skin is selected", async () => {
  const skins = new Skins();
  await skins.load();
  const image = Promise.withResolvers<Awaited<ReturnType<typeof loadImage>>>();
  vi.mocked(open).mockResolvedValue("two.png");
  vi.mocked(api.addSkin).mockResolvedValue(skin("two"));
  vi.mocked(loadImage).mockReturnValueOnce(image.promise);
  vi.mocked(inferModelType).mockReturnValue("slim");
  const add = skins.add();
  await vi.waitFor(() => expect(loadImage).toHaveBeenCalledOnce());
  skins.selected = "one";
  skins.library.reverse();
  image.resolve({} as Awaited<ReturnType<typeof loadImage>>);
  await add;
  expect(api.setSkinVariant).toHaveBeenCalledWith("two", "slim");
  expect(skins.preview?.variant).toBe("classic");
  expect(skins.library).toHaveLength(2);
  await skins.add();
  expect(inferModelType).toHaveBeenCalledTimes(2);
  expect(skins.preview?.variant).toBe("slim");
});

test("a failed arm change rolls back the correct item and releases the controls", async () => {
  const skins = new Skins();
  await skins.load();
  const saving = Promise.withResolvers<void>();
  vi.mocked(api.setSkinVariant).mockReturnValueOnce(saving.promise);
  const change = skins.setVariant("one", "slim");
  expect(skins.library[0].variant).toBe("slim");
  expect(skins.canWrite).toBe(false);
  await skins.remove("one");
  expect(api.removeSkin).not.toHaveBeenCalled();
  saving.reject("disk");
  await change;
  expect(skins.library[0].variant).toBe("classic");
  expect(skins.canWrite).toBe(true);
  expect(skins.actionError).toBe("disk");
  await skins.setVariant("one", "slim");
  expect(skins.library[0].variant).toBe("slim");
  expect(skins.actionError).toBe("");
});

test("a failed deletion keeps the selected skin available", async () => {
  const skins = new Skins();
  await skins.load();
  skins.selected = "two";
  vi.mocked(api.removeSkin).mockRejectedValueOnce("locked");
  await skins.remove("two");
  expect(skins.actionError).toBe("locked");
  expect(skins.preview?.id).toBe("two");
  await skins.remove("two");
  expect(skins.selected).toBeNull();
  expect(skins.library.map((item) => item.id)).toEqual(["one"]);
});
