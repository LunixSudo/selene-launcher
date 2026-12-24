import { afterEach, assert, beforeEach, expect, test, vi } from "vitest";
import { watchTexture } from "./skin-texture.ts";

const decode = vi.fn<() => Promise<void>>();

beforeEach(() => {
  decode.mockReset().mockResolvedValue(undefined);
  vi.stubGlobal(
    "Image",
    class {
      src = "";
      decode = decode;
    },
  );
});

afterEach(() => vi.unstubAllGlobals());

async function settle() {
  await new Promise((resolve) => setTimeout(resolve, 0));
}

test("retry restores the failed portraits and swatches for just that texture", async () => {
  decode.mockRejectedValueOnce(new Error()).mockRejectedValueOnce(new Error());
  const avatar = vi.fn();
  const swatch = vi.fn();
  const unrelated = vi.fn();
  const failed = vi.fn();
  const stopAvatar = watchTexture("same", avatar, failed);
  const stopSwatch = watchTexture("same", swatch);
  const stopOther = watchTexture("other", unrelated);
  await settle();
  expect(failed).toHaveBeenCalledOnce();
  expect(avatar).not.toHaveBeenCalled();
  expect(decode).toHaveBeenCalledTimes(2);

  const model = vi.fn();
  const stopModel = watchTexture("same", model);
  await settle();
  expect(decode).toHaveBeenCalledTimes(3);
  expect(avatar).toHaveBeenCalledOnce();
  expect(swatch).toHaveBeenCalledOnce();
  const image = model.mock.calls[0]?.[0];
  assert.isDefined(image);
  expect(avatar.mock.calls[0]?.[0]).toBe(image);
  expect(swatch.mock.calls[0]?.[0]).toBe(image);
  expect(unrelated).not.toHaveBeenCalled();
  const stopCached = watchTexture("same", vi.fn());
  await settle();
  expect(avatar).toHaveBeenCalledOnce();
  expect(decode).toHaveBeenCalledTimes(3);
  stopAvatar();
  stopSwatch();
  stopModel();
  stopOther();
  stopCached();
});

test("leaving before failure or before a retry detaches the old view", async () => {
  decode.mockRejectedValueOnce(new Error());
  const stale = vi.fn();
  const stop = watchTexture("old", stale, stale);
  stop();
  const removed = watchTexture("old", stale);
  await settle();
  removed();
  const next = vi.fn();
  const close = watchTexture("old", next);
  await settle();
  expect(stale).not.toHaveBeenCalled();
  expect(next).toHaveBeenCalledOnce();
  expect(decode).toHaveBeenCalledTimes(2);
  close();
});

test("a failed canvas draw does not prevent other views from receiving the image", async () => {
  const failed = vi.fn();
  const valid = vi.fn();
  const stop = watchTexture(
    "draw",
    () => {
      throw new Error("detached canvas");
    },
    failed,
  );
  const other = watchTexture("draw", valid);
  await settle();
  expect(failed).toHaveBeenCalledOnce();
  expect(valid).toHaveBeenCalledOnce();
  expect(decode).toHaveBeenCalledOnce();
  stop();
  other();
});
