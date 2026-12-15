import { beforeEach, expect, test, vi } from "vitest";
import { api, type ProjectPage, type ProjectVersion } from "#lib/api.ts";
import { ProjectDetails, type ProjectView } from "./project-details.svelte.ts";

vi.mock("#lib/errors.ts", () => ({ describeError: String }));
vi.mock("#lib/api.ts", () => ({
  api: {
    projectPage: vi.fn(),
    projectVersions: vi.fn(),
    curseforgeChangelog: vi.fn(),
    installVersion: vi.fn(),
  },
}));

const page: ProjectPage = {
  title: "Test",
  description: "",
  format: "html",
  body: "",
  iconUrl: null,
  gallery: [],
  pageUrl: "",
  downloads: 0,
};

const release: ProjectVersion = {
  id: "200",
  versionNumber: "2",
  name: "Latest",
  published: null,
  channel: "release",
  changelog: null,
};

const selection = {
  instanceId: "demo",
  kind: "dataPack",
  world: "My world",
  project: { source: "curseforge", id: "42" },
  installedFile: "pack.zip",
  installedVersion: "1",
} as const;

function open(view: ProjectView = "about") {
  const installed = vi.fn();
  const card = new ProjectDetails(selection, view, installed);
  const close = card.start();
  return { card, close, installed };
}

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.projectPage).mockResolvedValue(page);
  vi.mocked(api.projectVersions).mockResolvedValue([release]);
  vi.mocked(api.curseforgeChangelog).mockResolvedValue("Changes");
  vi.mocked(api.installVersion).mockResolvedValue(undefined);
});

test("description does not preload versions and tab switches reuse the pending result", async () => {
  const versions = Promise.withResolvers<ProjectVersion[]>();
  vi.mocked(api.projectVersions).mockReturnValueOnce(versions.promise);
  const { card } = open();
  expect(api.projectVersions).not.toHaveBeenCalled();
  card.select("versions");
  card.select("about");
  card.select("versions");
  versions.resolve([release]);
  await versions.promise;
  expect(card.versions.value).toEqual([release]);
  card.select("about");
  card.select("versions");
  expect(api.projectVersions).toHaveBeenCalledTimes(1);
});

test("a failed versions request is retryable and different from an empty result", async () => {
  vi.mocked(api.projectVersions).mockRejectedValueOnce("offline").mockResolvedValueOnce([]);
  const { card } = open("versions");
  await Promise.resolve();
  expect(card.versions.error).toBe("offline");
  expect(card.versions.value).toBeUndefined();
  await card.versions.load();
  expect(card.versions.error).toBe("");
  expect(card.versions.value).toEqual([]);
  expect(api.projectPage).toHaveBeenCalledTimes(1);
});

test("retrying a description leaves the list of versions alone", async () => {
  vi.mocked(api.projectPage).mockRejectedValueOnce("offline");
  const { card } = open("versions");
  await Promise.resolve();
  expect(card.page.error).toBe("offline");
  expect(card.versions.value).toEqual([release]);
  await card.page.load();
  expect(card.page.value).toEqual(page);
  expect(card.page.error).toBe("");
  expect(api.projectVersions).toHaveBeenCalledTimes(1);
});

test("rapidly reopening a changelog shares one request within a single card", async () => {
  const old = Promise.withResolvers<string>();
  vi.mocked(api.curseforgeChangelog).mockReturnValueOnce(old.promise);
  const previous = open("versions");
  previous.card.toggleChangelog(release);
  previous.card.toggleChangelog(release);
  previous.card.toggleChangelog(release);
  expect(api.curseforgeChangelog).toHaveBeenCalledTimes(1);
  previous.close();
  const { card } = open("versions");
  card.toggleChangelog(release);
  old.resolve("Old");
  await vi.waitFor(() => expect(card.expanded?.log.value).toBe("Changes"));
  expect(api.curseforgeChangelog).toHaveBeenCalledTimes(2);
});

test("a changelog can be retried after failure and caches an empty reply", async () => {
  vi.mocked(api.curseforgeChangelog).mockRejectedValueOnce("offline").mockResolvedValueOnce("");
  const { card } = open("versions");
  card.toggleChangelog(release);
  await vi.waitFor(() => expect(card.expanded?.log.error).toBe("offline"));
  await card.expanded?.log.load();
  expect(card.expanded?.log.value).toBe("");
  expect(card.expanded?.log.error).toBe("");
  card.toggleChangelog(release);
  card.toggleChangelog(release);
  expect(api.curseforgeChangelog).toHaveBeenCalledTimes(2);
});

test("Modrinth changelogs are read from the version without contacting CurseForge", async () => {
  const card = new ProjectDetails(
    { ...selection, project: { source: "modrinth", id: "demo" } },
    "versions",
    vi.fn(),
  );
  card.toggleChangelog({ ...release, changelog: "Notes" });
  await Promise.resolve();
  expect(card.expanded?.log.value).toBe("Notes");
  card.toggleChangelog({ ...release, id: "older" });
  await Promise.resolve();
  expect(card.expanded?.log.value).toBe("");
  expect(api.curseforgeChangelog).not.toHaveBeenCalled();
});

test("install acts once on the selected world and cannot close a reopened dialog", async () => {
  const saved = Promise.withResolvers<void>();
  vi.mocked(api.installVersion).mockReturnValueOnce(saved.promise);
  const previous = open("versions");
  const work = previous.card.install(release);
  await previous.card.install(release);
  expect(api.installVersion).toHaveBeenCalledTimes(1);
  expect(api.installVersion).toHaveBeenCalledWith(
    "demo",
    "dataPack",
    "My world",
    selection.project,
    "200",
    "pack.zip",
  );
  previous.close();
  const current = open("versions");
  saved.resolve();
  await work;
  expect(previous.installed).not.toHaveBeenCalled();
  expect(current.installed).not.toHaveBeenCalled();
  expect(current.card.busy).toBeNull();
});

test("a failed installation keeps the card open and releases its button for retry", async () => {
  vi.mocked(api.installVersion).mockRejectedValueOnce("offline");
  const { card, installed } = open("versions");
  await card.install({ ...release, versionNumber: "1" });
  expect(api.installVersion).not.toHaveBeenCalled();
  await card.install(release);
  expect(card.installError).toBe("offline");
  expect(card.busy).toBeNull();
  expect(installed).not.toHaveBeenCalled();
  await card.install(release);
  expect(card.installError).toBe("");
  expect(installed).toHaveBeenCalledTimes(1);
});
