import { openUrl } from "@tauri-apps/plugin-opener";
import { beforeEach, expect, test, vi } from "vitest";
import { browserLink, openExternal, webAddress } from "./external-links.svelte.ts";

vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));

beforeEach(() => {
  vi.resetAllMocks();
  browserLink.issue = undefined;
});

test("normalizes web addresses and keeps fragments, ports and encoded query values", () => {
  expect(webAddress("https://example.org:8443/Мир?q=A%2BB#info")).toBe(
    "https://example.org:8443/%D0%9C%D0%B8%D1%80?q=A%2BB#info",
  );
  expect(webAddress("http://example.org")).toBe("http://example.org/");
});

test("unsupported addresses stay out of the system opener and the fallback field", async () => {
  for (const href of [
    "",
    "notes.md",
    "file:///test.txt",
    "https://user@example.org/",
    "mailto:name@example.org",
  ]) {
    await openExternal(href);
    expect(browserLink.issue).toEqual({});
  }
  expect(openUrl).not.toHaveBeenCalled();
});

test("shows the intended address even if the opener returns an unrelated error", async () => {
  vi.mocked(openUrl).mockRejectedValueOnce(new Error("not available"));
  const address = "https://example.org/downloads";
  await openExternal(address);
  expect(browserLink.issue).toEqual({ address });
  await openExternal(address);
  expect(browserLink.issue).toBeUndefined();
});

test("does not interrupt a new link with a delayed failure from an older click", async () => {
  const request = Promise.withResolvers<void>();
  vi.mocked(openUrl).mockReturnValueOnce(request.promise);
  const old = openExternal("https://example.org/1");
  await openExternal("https://example.org/2");
  request.reject(new Error("old"));
  await old;
  expect(browserLink.issue).toBeUndefined();
});
