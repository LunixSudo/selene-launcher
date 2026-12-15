import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { type MessageKey, t } from "#lib/i18n/index.svelte.ts";
import {
  childPath,
  editorUrl,
  parentFolder,
  readServerText,
  serverFileError,
  textFile,
  writeServerText,
} from "#lib/server-files.ts";
import { type FileBuffer, serverEditor } from "#lib/state/server-editor.svelte.ts";
import { serverFolder } from "#lib/state/server-folder.svelte.ts";
import { goto } from "$app/navigation";

export interface WorkspaceOptions {
  id: string;
  running: boolean;
  expanded?: boolean;
  detached?: boolean;
  initialPath?: string;
}

interface Confirmation {
  label: MessageKey;
  message: string;
  action: () => Promise<void>;
}

const zipFilter = [{ name: "ZIP", extensions: ["zip"] }];

export class ServerWorkspace {
  readonly session;
  readonly drafts;
  readonly browser = serverFolder(
    () => this,
    () => (this.options().expanded ? null : this.folder),
  );
  readOnly = $derived.by(() => this.options().running || !this.session.writable);
  private alive = false;
  private requestNumber = 0;
  folder = $state("");
  revision = $state(0);
  private disk = $state.raw<FileBuffer | null>(null);
  file = $derived.by(() => this.disk && (this.drafts.get(this.disk.path) ?? this.disk));
  dirty = $derived.by(() => this.file !== null && this.drafts.has(this.file.path));
  busy = $state(false);
  error = $state("");
  status = $state<MessageKey | null>(null);
  creating = $state(false);
  name = $state("");
  nameError = $state("");
  confirming = $state(false);
  pending = $state.raw<Confirmation | null>(null);

  constructor(private readonly options: () => WorkspaceOptions) {
    this.session = serverEditor(options().id);
    this.drafts = this.session.drafts;
  }

  mount() {
    const { initialPath, detached } = this.options();
    let first = true;
    let openQueue = Promise.resolve();
    this.alive = true;
    const native = getCurrentWindow();
    const acquire = () => {
      if (first) {
        first = false;
        const path = this.session.selected || initialPath || [...this.drafts.keys()].at(-1);
        if (path) void this.openFile(path);
      } else {
        this.revision++;
        if (this.session.selected) void this.openFile(this.session.selected);
      }
    };
    if (initialPath) this.selectTab(initialPath);
    const detach = this.session.attach(acquire);
    const drain = () => {
      openQueue = openQueue
        .then(async () => {
          if (!this.alive) return;
          const paths = await invoke<string[]>("take_server_editor_files");
          for (const path of paths) {
            if (!this.alive) break;
            if (!this.session.restored) {
              this.selectTab(path);
              continue;
            }
            await this.openFile(path);
          }
        })
        .catch((err) => {
          if (this.alive) this.error = serverFileError(err);
        });
    };
    const requests = detached
      ? listen("server-editor-open", drain)
          .then((stop) => {
            if (this.alive) drain();
            return stop;
          })
          .catch((err) => {
            this.error = serverFileError(err);
          })
      : null;
    const closing = detached
      ? native
          .onCloseRequested(async (event) => {
            event.preventDefault();
            try {
              await this.session.finish();
              await native.destroy();
            } catch (err) {
              this.error = serverFileError(err);
            }
          })
          .catch((err) => {
            this.error = serverFileError(err);
          })
      : null;
    return () => {
      this.alive = false;
      detach();
      void requests?.then((stop) => stop?.());
      void closing?.then((stop) => stop?.());
    };
  }

  confirm(action: () => Promise<void>) {
    return this.session.track(this.perform(action));
  }

  private async perform(action: () => Promise<void>) {
    if (this.busy) return;
    this.busy = true;
    this.status = null;
    this.error = "";
    try {
      await action();
    } catch (err) {
      this.error = serverFileError(err);
    } finally {
      this.busy = false;
    }
  }

  private writable() {
    if (this.readOnly) throw new Error(t("workbench.stop"));
  }

  private async read(path: string) {
    const original = await readServerText(this.session.id, path);
    return { path, original, text: original.replace(/\r\n/g, "\n") };
  }

  private selectTab(path: string) {
    if (this.options().expanded && !this.session.tabs.includes(path)) this.session.tabs.push(path);
    this.session.selected = path;
  }

  async openFile(path: string) {
    if (!textFile.test(path)) return;
    const request = ++this.requestNumber;
    this.selectTab(path);
    this.folder = parentFolder(path);
    this.disk = this.drafts.get(path) ?? null;
    this.error = "";
    this.status = null;
    if (this.disk) return;
    try {
      const loaded = await this.read(path);
      if (request === this.requestNumber && this.alive) this.disk = loaded;
    } catch (err) {
      if (request === this.requestNumber && this.alive) this.error = serverFileError(err);
    }
  }

  async openEditor(path: string, windowed: boolean) {
    const { id, detached } = this.options();
    try {
      await this.session.finish();
      if (windowed && !detached) await invoke("open_server_editor", { id, path });
      else if (!this.options().expanded) await goto(editorUrl(id, path));
    } catch (err) {
      this.error = serverFileError(err);
    }
  }

  closeTab(path: string) {
    const close = async () => {
      const index = this.session.tabs.indexOf(path);
      if (index < 0) return;
      if (this.drafts.has(path)) {
        if (this.readOnly) return;
        this.session.update(path, null);
        await this.session.flush();
      }
      this.session.tabs.splice(index, 1);
      if (this.session.selected !== path) return;
      const next = this.session.tabs[Math.min(index, this.session.tabs.length - 1)];
      if (next) await this.openFile(next);
      else {
        this.requestNumber++;
        this.session.selected = "";
        this.disk = null;
      }
    };
    if (this.drafts.has(path))
      this.ask("workbench.discard", t("workbench.discardAsk", { path }), close);
    else void close();
  }

  edit(text: string) {
    if (!this.file || this.readOnly || this.busy) return;
    this.status = null;
    const changed = { ...this.file, text };
    if (this.file.original !== null && text === this.file.original.replace(/\r\n/g, "\n")) {
      this.disk = changed;
      this.session.update(this.file.path, null);
    } else {
      this.session.update(this.file.path, changed);
    }
  }

  saveFile() {
    const current = this.file;
    if (!current || !this.dirty || this.busy || this.readOnly) return;
    return this.session.track(
      this.perform(async () => {
        this.writable();
        // Редактор использует LF, а на диске сохраняем исходный формат строк.
        const text = current.original?.includes("\r\n")
          ? current.text.replace(/\n/g, "\r\n")
          : current.text;
        await writeServerText(this.session.id, current.path, current.original, text);
        if (this.disk?.path === current.path) this.disk = { ...current, original: text };
        const latest = this.drafts.get(current.path);
        if (latest === current) this.session.update(current.path, null);
        else if (latest) this.session.update(current.path, { ...latest, original: text });
        await this.session.flush();
        if (current.original === null) this.revision++;
        this.status = "workbench.saved";
      }),
    );
  }

  beginCreate() {
    this.name = "";
    this.nameError = "";
    this.creating = true;
  }

  createFile() {
    if (this.readOnly || this.busy) return;
    const filename = this.name.trim();
    if (
      !textFile.test(filename) ||
      /[<>:"/\\|?*]/.test(filename) ||
      (!this.folder && /^(eula\.txt|selene-server\.json)$/i.test(filename)) ||
      this.browser.items.some((entry) => entry.name.toLowerCase() === filename.toLowerCase()) ||
      this.drafts.has(childPath(this.folder, filename))
    ) {
      this.nameError = t("workbench.invalidPath");
      return;
    }
    this.requestNumber++;
    const next = { path: childPath(this.folder, filename), original: null, text: "" };
    this.session.update(next.path, next);
    this.selectTab(next.path);
    this.disk = next;
    this.creating = false;
    this.status = null;
    this.error = "";
  }

  private ask(label: MessageKey, message: string, action: () => Promise<void>) {
    this.pending = { label, message, action };
    this.confirming = true;
  }

  discard() {
    const current = this.file;
    if (!current) return;
    this.ask("workbench.discard", t("workbench.discardAsk", { path: current.path }), async () => {
      // При конфликте сначала читаем версию с диска, чтобы при ошибке не потерять черновик.
      this.writable();
      if (this.drafts.get(current.path) !== current) return;
      const loaded = current.original === null ? null : await this.read(current.path);
      if (this.disk?.path === current.path) this.disk = loaded;
      this.session.update(current.path, null);
      await this.session.flush();
      this.revision++;
    });
  }

  private refreshAfterArchive() {
    this.requestNumber++;
    if (this.disk && !this.drafts.has(this.disk.path)) this.disk = null;
    this.folder = "";
    this.revision++;
  }

  exportZip() {
    return this.perform(async () => {
      const path = await save({ filters: zipFilter, defaultPath: "server.zip" });
      if (!path) return;
      this.writable();
      await invoke("server_export_zip", { id: this.session.id, path });
      this.status = "workbench.exported";
    });
  }

  importZip(world: boolean) {
    return this.perform(async () => {
      const path = await open({ filters: zipFilter });
      if (!path) return;
      const label = world ? "workbench.restore" : "workbench.importZip";
      const archive = path.split(/[\\/]/).at(-1) ?? path;
      const message = t(world ? "workbench.restoreAsk" : "workbench.importAsk", { archive });
      this.ask(label, message, async () => {
        this.writable();
        if (world) await invoke("server_reset_world", { id: this.session.id, template: path });
        else await invoke("server_import_zip", { id: this.session.id, path });
        this.refreshAfterArchive();
        this.status = world ? "workbench.restored" : "workbench.imported";
      });
    });
  }

  resetWorld() {
    this.ask("workbench.reset", t("workbench.resetAsk"), async () => {
      this.writable();
      await invoke("server_reset_world", { id: this.session.id, template: null });
      this.refreshAfterArchive();
      this.status = "workbench.archived";
    });
  }

  openBackups() {
    return this.perform(() => invoke<void>("server_open_backups", { id: this.session.id }));
  }
}
