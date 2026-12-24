import { api, type GameLog, type LogSnapshot } from "#lib/api.ts";
import { retainedLines } from "#lib/log.ts";
import { onGameLog } from "./game-events.svelte.ts";

type Level = "warn" | "error" | "";

function level(text: string): Level {
  if (/\b(ERROR|FATAL)\b|Exception|^\s+(?:at |Suppressed:)|^Caused by:/.test(text)) return "error";
  return /\bWARN\b/.test(text) ? "warn" : "";
}

function line(number: number, text: string) {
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
  private notified = 0;
  private reading = false;
  private request = 0;
  private copyRequest = 0;

  lines = $state.raw<Line[]>([]);
  loading = $state(false);
  failed = $state(false);
  filter = $state("");
  copyStatus = $state<"idle" | "copied" | "failed">("idle");
  severity = $state<Level>("");
  private matches = $derived.by(() => {
    const query = this.filter.toLowerCase();
    return query
      ? this.lines.filter((item) => item.text.toLowerCase().includes(query))
      : this.lines;
  });
  counts = $derived.by(() => {
    const totals = { warn: 0, error: 0 };
    for (const { level } of this.matches) {
      if (level) totals[level]++;
    }
    return totals;
  });
  visible = $derived(
    this.severity ? this.matches.filter((line) => line.level === this.severity) : this.matches,
  );
  groups = $derived(groupLines(this.visible));

  constructor(private readonly id: string) {}

  connect = () => {
    const unsubscribe = onGameLog(this.changed);
    void this.load();
    return () => {
      this.request++;
      this.reading = false;
      this.copyRequest++;
      this.loading = false;
      unsubscribe();
    };
  };

  private changed = ({ instanceId, end }: GameLog) => {
    if (instanceId !== this.id || end <= this.end) return;
    this.notified = Math.max(this.notified, end);
    if (!this.reading) void this.refresh();
  };

  private append(snapshot: LogSnapshot) {
    const { end, lines } = snapshot;
    const start = end - lines.length;
    const previous = retainedLines(this.lines, this.end, snapshot);
    this.lines = previous.concat(lines.map((text, i) => line(start + i, text)));
    this.end = end;
  }

  private async refresh() {
    const request = ++this.request;
    this.reading = true;
    try {
      do {
        const notified = this.notified;
        const snapshot = await api.gameLog(this.id, this.end);
        if (request !== this.request) return;
        this.append(snapshot);
        this.failed = false;
        if (this.notified === notified) break;
      } while (this.notified > this.end);
    } catch {
      if (request === this.request) this.failed = true;
    } finally {
      if (request === this.request) {
        this.reading = false;
        this.loading = false;
      }
    }
  }

  load = () => {
    this.loading = true;
    return this.refresh();
  };

  clear = () => {
    this.request++;
    this.copyRequest++;
    this.reading = false;
    this.end = Math.max(this.end, this.notified);
    this.loading = false;
    this.failed = false;
    this.lines = [];
    this.copyStatus = "idle";
  };

  copy = async () => {
    const request = ++this.copyRequest;
    try {
      await navigator.clipboard.writeText(this.visible.map((item) => item.text).join("\n"));
      if (request === this.copyRequest) this.copyStatus = "copied";
    } catch {
      if (request === this.copyRequest) this.copyStatus = "failed";
    }
  };
}
