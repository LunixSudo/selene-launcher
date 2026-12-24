import { afterEach, expect, test, vi } from "vitest";
import { playClick, prepareClickSound } from "./sound.ts";

afterEach(() => vi.unstubAllGlobals());

function setup(sampleRate = 48000) {
  const request = vi.fn((_run: () => void) => 12);
  const cancel = vi.fn();
  const suspend = vi.fn(async () => {});
  const close = vi.fn(async () => {});
  const resume = vi.fn(async () => {});
  const samples = new Float32Array(Math.ceil(sampleRate * 0.04));
  const start = vi.fn();
  const buffer = { getChannelData: () => samples };
  const createBuffer = vi.fn(() => buffer);
  const createBufferSource = vi.fn(() => ({ start, connect: vi.fn(), buffer: null }));
  const context = vi.fn(
    class {
      state = "running";
      sampleRate = sampleRate;
      resume = resume;
      suspend = suspend;
      close = close;
      createBuffer = createBuffer;
      createBufferSource = createBufferSource;
    },
  );
  vi.stubGlobal("document", { hidden: false });
  vi.stubGlobal("window", { requestIdleCallback: request, cancelIdleCallback: cancel });
  vi.stubGlobal("AudioContext", context);
  const stop = prepareClickSound();
  const idle = request.mock.calls[0]?.[0];
  if (!idle) throw new Error("Missing idle callback");
  return {
    idle,
    cancel,
    stop,
    context,
    suspend,
    close,
    resume,
    samples,
    buffer,
    createBuffer,
    createBufferSource,
    start,
  };
}

test("preparing feedback waits until idle and suspends the device until the first tap", () => {
  const { idle, stop, context, suspend, close } = setup();
  expect(context).not.toHaveBeenCalled();
  idle();
  expect(context).toHaveBeenCalledOnce();
  expect(suspend).toHaveBeenCalledOnce();
  stop();
  expect(close).toHaveBeenCalledOnce();
});

test("disabling feedback cancels pending work without opening the audio device", () => {
  const { stop, context, cancel } = setup();
  stop();
  expect(cancel).toHaveBeenCalledWith(12);
  expect(context).not.toHaveBeenCalled();
});

test("a hidden window does not warm up audio", () => {
  const { idle, stop, context } = setup();
  Object.assign(document, { hidden: true });
  idle();
  stop();
  expect(context).not.toHaveBeenCalled();
});

test.each([44100, 48000, 96000])("the tap has a soft onset and a silent tail at %i Hz", (rate) => {
  const { idle, stop, samples, createBuffer, start } = setup(rate);
  idle();
  expect(createBuffer).toHaveBeenCalledWith(1, samples.length, rate);
  expect(start).not.toHaveBeenCalled();
  expect(Math.abs(samples[0] ?? 1)).toBe(0);
  expect(Math.abs(samples.at(-1) ?? 1)).toBe(0);
  const peaks = samples.map(Math.abs);
  const peak = Math.max(...peaks);
  expect(peak).toBeGreaterThan(0.03);
  expect(peak).toBeLessThan(0.05);
  expect(Math.max(...peaks.slice(0, Math.floor(rate / 2000)))).toBeLessThan(peak / 4);
  expect(Math.max(...peaks.slice(Math.floor(rate * 0.03)))).toBeLessThan(0.001);
  stop();
});

test("a click before idle prepares one buffer and reuses it for subsequent taps", () => {
  const { idle, stop, context, suspend, resume, start, createBuffer, createBufferSource, buffer } =
    setup();
  playClick();
  idle();
  expect(suspend).not.toHaveBeenCalled();
  Object.assign(context.mock.instances[0] ?? {}, { state: "suspended" });
  playClick();
  expect(resume).toHaveBeenCalledOnce();
  expect(start).toHaveBeenCalledTimes(2);
  expect(context).toHaveBeenCalledOnce();
  expect(createBuffer).toHaveBeenCalledOnce();
  expect(createBufferSource).toHaveBeenCalledTimes(2);
  for (const result of createBufferSource.mock.results) expect(result.value.buffer).toBe(buffer);
  stop();
});

test("buttons keep working when the audio device cannot be opened", () => {
  const { idle, stop } = setup();
  vi.stubGlobal(
    "AudioContext",
    class {
      constructor() {
        throw new DOMException("Device unavailable", "NotSupportedError");
      }
    },
  );
  expect(idle).not.toThrow();
  expect(playClick).not.toThrow();
  stop();
});
