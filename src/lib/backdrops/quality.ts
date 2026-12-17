import type { Gpu } from "../gpu.ts";

const LAPTOP_PIXELS = 1366 * 768;
const MAX_PIXELS = 2560 * 1440;
const SOFTWARE_PIXELS = 640 * 360;

export function backdropSize(
  width: number,
  height: number,
  pixelRatio: number,
  gpu: Gpu | null,
  detail: number | "still",
) {
  const still = detail === "still";
  let budget = gpu?.weak && !still ? LAPTOP_PIXELS : MAX_PIXELS;
  if (gpu?.software) budget = still ? LAPTOP_PIXELS : SOFTWARE_PIXELS;
  const native = Math.min(pixelRatio, Math.sqrt(budget / Math.max(1, width * height)));
  const scale = still ? native : native * detail;
  return {
    width: Math.max(1, Math.round(width * scale)),
    height: Math.max(1, Math.round(height * scale)),
  };
}

const DETAIL = [1, 0.8, 0.625, 0.5];
const SAMPLE_MS = 1200;
const LATE_MS = 36;

/** Measure the webview's frames, including the ones between background draws. */
export class BackdropPacing {
  private readonly baseline: number;
  private level = 0;
  private duration = 0;
  private late = 0;
  private busySamples = 0;
  private smoothSamples = 0;

  constructor(weak: boolean) {
    this.baseline = 1000 / (weak ? 15 : 30);
  }

  get detail() {
    return DETAIL[Math.min(this.level, DETAIL.length - 1)];
  }

  get interval() {
    return this.level === DETAIL.length ? this.baseline * 2 : this.baseline;
  }

  resetSample() {
    this.duration = 0;
    this.late = 0;
    this.busySamples = 0;
    this.smoothSamples = 0;
  }

  sample(interval: number) {
    this.duration += interval;
    if (interval > LATE_MS) this.late++;
    if (this.duration < SAMPLE_MS) return;

    // Let an isolated scene transition finish without lowering the detail of the next scene.
    this.busySamples = this.late >= 4 ? this.busySamples + 1 : 0;
    this.smoothSamples = this.late === 0 ? this.smoothSamples + 1 : 0;
    if (this.busySamples >= 2) {
      this.level = Math.min(this.level + 1, DETAIL.length);
      this.busySamples = 0;
    } else if (this.smoothSamples >= 5) {
      this.level = Math.max(this.level - 1, 0);
      this.smoothSamples = 0;
    }
    this.duration = 0;
    this.late = 0;
  }
}
