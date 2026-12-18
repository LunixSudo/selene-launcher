import { invoke } from "@tauri-apps/api/core";
import { serverFileError } from "#lib/server-files.ts";

export interface Choice {
  value: string;
  label: string;
  detail?: string;
  shortcut?: string;
}

export interface PickerOptions {
  label: string;
  choices: Choice[];
  select: (value: string) => void;
  dismiss: () => void;
  files?: boolean;
  loading?: boolean;
  error?: string;
  retry?: () => void;
  limited?: boolean;
}

export function fileChoices(paths: Iterable<string>): Choice[] {
  return Array.from(new Set(paths), (value) => {
    const at = value.lastIndexOf("/");
    return { value, label: value.slice(at + 1), detail: at < 0 ? "" : value.slice(0, at) };
  });
}

function rank(choice: Choice, query: string) {
  const name = choice.label.toLowerCase();
  if (name === query) return 0;
  if (name.startsWith(query)) return 1;
  if (name.includes(query)) return 2;
  const text = choice.shortcut ? choice.shortcut.toLowerCase() : choice.value.toLowerCase();
  if (text.includes(query)) return 3;
  let index = 0;
  for (const letter of query) {
    if (letter === " ") continue;
    const at = text.indexOf(letter, index);
    if (at < 0) return -1;
    index = at + letter.length;
  }
  return 4;
}

export function matchChoices(choices: Choice[], input: string) {
  const query = input.trim().toLowerCase().replaceAll("\\", "/");
  if (!query) return choices.slice(0, 60);
  const groups: Choice[][] = [[], [], [], [], []];
  for (const choice of choices) {
    const group = rank(choice, query);
    if (group >= 0 && groups[group].length < 60) groups[group].push(choice);
  }
  return groups.flat().slice(0, 60);
}

export class EditorPicker {
  query = $state("");
  index = $state(0);
  results = $derived.by(() => matchChoices(this.options().choices, this.query));

  constructor(private readonly options: () => PickerOptions) {}

  type(text: string) {
    this.query = text;
    this.index = 0;
  }

  navigate = (event: KeyboardEvent) => {
    if (event.isComposing || event.defaultPrevented) return;
    if (event.key === "Enter") {
      event.preventDefault();
      const entry = this.results[this.index];
      if (entry) this.options().select(entry.value);
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const count = this.results.length;
      const delta = event.key === "ArrowDown" ? 1 : -1;
      if (count) this.index = (this.index + delta + count) % count;
    }
  };
}

export class FilePicker {
  loading = $state(false);
  visible = $state(false);
  error = $state("");
  limited = $state(false);
  private paths = $state.raw<string[]>([]);
  private request = 0;
  choices = $derived.by(() => fileChoices([...this.recent(), ...this.paths]));

  constructor(
    private readonly id: string,
    private readonly recent: () => string[],
  ) {}

  close = () => {
    this.request++;
    this.visible = false;
    this.paths = [];
    this.loading = false;
  };

  open = async () => {
    const request = ++this.request;
    this.visible = true;
    this.loading = true;
    this.error = "";
    this.limited = false;
    try {
      const result = await invoke<{ paths: string[]; truncated: boolean }>("server_file_index", {
        id: this.id,
      });
      if (request !== this.request) return;
      this.paths = result.paths;
      this.limited = result.truncated;
    } catch (error) {
      if (request === this.request) this.error = serverFileError(error);
    } finally {
      if (request === this.request) this.loading = false;
    }
  };
}
