import { beforeEach, expect, test, vi } from "vitest";
import { api } from "#lib/api.ts";
import { Privacy } from "./privacy.svelte.ts";

vi.mock("#lib/api.ts", () => ({
  api: { privacyStatus: vi.fn(), acceptPrivacy: vi.fn() },
}));

beforeEach(() => {
  vi.resetAllMocks();
});

test("an existing acceptance opens the launcher without another write", async () => {
  const privacy = new Privacy();
  vi.mocked(api.privacyStatus).mockResolvedValueOnce({
    version: "v1",
    accepted: true,
    updated: false,
  });
  await privacy.check();
  expect(privacy.accepted).toBe(true);
  await privacy.accept();
  expect(api.acceptPrivacy).not.toHaveBeenCalled();
});

test("a failed check can only retry the read, never grant consent", async () => {
  const privacy = new Privacy();
  vi.mocked(api.privacyStatus)
    .mockRejectedValueOnce(new Error("unreadable"))
    .mockResolvedValueOnce({ version: "v2", accepted: false, updated: true });
  const first = privacy.check();
  await Promise.all([privacy.check(), privacy.accept(), first]);
  expect(privacy.phase).toBe("readFailed");
  await privacy.accept();
  expect(api.acceptPrivacy).not.toHaveBeenCalled();
  await privacy.check();
  expect(privacy.phase).toBe("review");
  expect(privacy.updated).toBe(true);
  expect(api.privacyStatus).toHaveBeenCalledTimes(2);
});

test("startup waits for a successful save, including a retry after a disk error", async () => {
  const privacy = new Privacy();
  const saved = Promise.withResolvers<void>();
  vi.mocked(api.privacyStatus).mockResolvedValueOnce({
    version: "v1",
    accepted: false,
    updated: false,
  });
  vi.mocked(api.acceptPrivacy)
    .mockRejectedValueOnce(new Error("full"))
    .mockReturnValueOnce(saved.promise);
  await privacy.check();
  expect(privacy.accepted).toBe(false);
  await privacy.accept();
  expect(privacy.phase).toBe("saveFailed");
  const writing = privacy.accept();
  await privacy.accept();
  expect(privacy.phase).toBe("saving");
  expect(privacy.accepted).toBe(false);
  expect(api.acceptPrivacy).toHaveBeenCalledTimes(2);
  saved.resolve();
  await writing;
  expect(privacy.accepted).toBe(true);
});
