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

// Lower the background cadence before giving up native pixels on a busy GPU.
const QUALITY = [
  { fps: 30, detail: 1 },
  { fps: 15, detail: 1 },
  { fps: 15, detail: 0.8 },
  { fps: 15, detail: 0.625 },
  { fps: 15, detail: 0.5 },
  { fps: 7.5, detail: 0.5 },
] as const;
const SAMPLE_MS = 1200;
const LATE_MS = 36;

/** Measure the webview's frames, including the ones between background draws. */
export class BackdropPacing {
  private readonly best: number;
  private level: number;
  private duration = 0;
  private late = 0;
  private busySamples = 0;
  private smoothSamples = 0;

  constructor(gpu: Gpu | null) {
    this.best = gpu?.software ? 1 : 0;
    this.level = this.best;
  }

  private get quality() {
    return QUALITY[this.level] ?? QUALITY[0];
  }

  get detail(): number {
    return this.quality.detail;
  }

  get interval() {
    return 1000 / this.quality.fps;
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
      this.level = Math.min(this.level + 1, QUALITY.length - 1);
      this.busySamples = 0;
    } else if (this.smoothSamples >= 5) {
      this.level = Math.max(this.level - 1, this.best);
      this.smoothSamples = 0;
    }
    this.duration = 0;
    this.late = 0;
  }
}
