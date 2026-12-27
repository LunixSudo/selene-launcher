export const MAX_FPS = 120;

/** Keep the target frame rate across different refresh rates. Skip missed frames after a stall. */
export function nextFrameTime(now: number, due: number, interval: number): number | null {
  const period = Math.max(1000 / MAX_FPS, interval);
  if (now + 0.5 < due) return null;
  const start = due === 0 || now - due >= period ? now : due;
  return start + period;
}
