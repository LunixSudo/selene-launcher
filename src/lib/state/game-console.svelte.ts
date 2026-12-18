import { api, type GameLog, type LogLine } from "#lib/api.ts";
import { onGameLog } from "./game-events.svelte.ts";

const MAX_LINES = 5000;

function level(text: string) {
  if (/\b(ERROR|FATAL)\b|Exception|^\s+at /.test(text)) return "error";
  return /\bWARN\b/.test(text) ? "warn" : "";
}

function line({ number, text }: LogLine) {
  return { number, text, level: level(text) };
}

type Line = ReturnType<typeof line>;

// Hundreds of consecutive messages often share a colour. Keep a single text
// node for each run so opening a full log doesn't mount 5,000 separate rows.
function groupLines(lines: Line[]) {
  const groups: Line[] = [];
  let previous: Line | undefined;
  for (const item of lines) {
    if (previous && previous.level === item.level) {
      previous.text += `\n${item.text}`;
    } else {
      previous = { ...item };
      groups.push(previous);
    }
  }
  return groups;
}

export class GameConsoleState {
  private end = 0;
  private request = 0;

  lines = $state.raw<Line[]>([]);
  loading = $state(false);
  failed = $state(false);
  filter = $state("");
  copyStatus = $state<"idle" | "copied" | "failed">("idle");
  visible = $derived.by(() => {
    const query = this.filter.toLowerCase();
    return query
      ? this.lines.filter((item) => item.text.toLowerCase().includes(query))
      : this.lines;
  });
  groups = $derived(groupLines(this.visible));

  constructor(private readonly id: string) {}

  connect = () => {
    const unsubscribe = onGameLog(this.append);
    void this.load();
    return () => {
      this.request++;
      unsubscribe();
    };
  };

  private append = (log: GameLog) => {
    if (log.instanceId !== this.id) return;
    const fresh = log.lines.filter((item) => item.number >= this.end);
    if (!fresh.length) return;
    this.end = fresh[fresh.length - 1].number + 1;
    this.lines = this.lines.concat(fresh.map(line)).slice(-MAX_LINES);
  };

  load = async () => {
    const request = ++this.request;
    this.loading = true;
    this.failed = false;
    try {
      const snapshot = await api.gameLog(this.id);
      if (request !== this.request) return;
      // The subscription can already have received the tail of this snapshot.
      const start = snapshot.end - snapshot.lines.length;
      const saved = snapshot.lines.map((text, i) => line({ number: start + i, text }));
      const newer = this.lines.filter((item) => item.number >= snapshot.end);
      this.lines = saved.concat(newer).slice(-MAX_LINES);
      this.end = Math.max(this.end, snapshot.end);
    } catch {
      if (request === this.request) this.failed = true;
    } finally {
      if (request === this.request) this.loading = false;
    }
  };

  clear = () => {
    this.lines = [];
    this.copyStatus = "idle";
  };

  copy = async () => {
    try {
      await navigator.clipboard.writeText(this.visible.map((item) => item.text).join("\n"));
      this.copyStatus = "copied";
    } catch {
      this.copyStatus = "failed";
    }
  };
}
