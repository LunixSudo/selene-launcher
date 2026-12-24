let click: { context: AudioContext; buffer: AudioBuffer } | undefined;

function createClick() {
  let context: AudioContext;
  try {
    context = new AudioContext();
  } catch {
    return undefined;
  }

  const buffer = context.createBuffer(1, Math.ceil(context.sampleRate * 0.04), context.sampleRate);
  const samples = buffer.getChannelData(0);
  for (let i = 0; i < samples.length; i++) {
    const time = i / context.sampleRate;
    const phase = 2 * Math.PI * time;
    const attack = 0.5 - 0.5 * Math.cos(Math.PI * Math.min(1, time / 0.0022));
    const release = (1 - i / (samples.length - 1)) ** 2;
    const body = 0.06 * Math.sin(235 * phase) * Math.exp(-time / 0.01);
    const tap = 0.03 * Math.sin(460 * phase) * Math.exp(-time / 0.006);
    const edge = 0.016 * Math.sin(820 * phase) * Math.exp(-time / 0.004);
    samples[i] = attack * release * (body + tap + edge);
  }
  return { context, buffer };
}

// Opening the output device on pointerdown can delay the first click by several frames.
export function prepareClickSound() {
  const idle = window.requestIdleCallback?.(() => {
    if (click || document.hidden) return;
    click = createClick();
    if (click?.context.state === "running") void click.context.suspend().catch(() => {});
  });
  return () => {
    if (idle !== undefined) window.cancelIdleCallback(idle);
    if (click) void click.context.close().catch(() => {});
    click = undefined;
  };
}

export function playClick() {
  click ??= createClick();
  if (!click) return;
  const { context, buffer } = click;
  if (context.state === "suspended") void context.resume().catch(() => {});
  const source = context.createBufferSource();
  source.buffer = buffer;
  source.connect(context.destination);
  source.start();
}
