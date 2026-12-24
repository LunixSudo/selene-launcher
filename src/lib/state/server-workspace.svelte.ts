import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { SvelteSet } from "svelte/reactivity";
import { editorContents, editorDocument } from "#lib/editor-document.ts";
import { type MessageKey, t } from "#lib/i18n/index.svelte.ts";
import { serverError, serverText } from "#lib/i18n/local-servers.ts";
import { local, type ServerBackup } from "#lib/local-servers.ts";
import type { EditorTab } from "#lib/server-code-editor.ts";
import {
  childPath,
  editorUrl,
  parentFolder,
  readServerText,
  validateNewServerFile,
  writeServerText,
} from "#lib/server-files.ts";
import { shortcutCode } from "#lib/shortcut-code.ts";
import { type FileBuffer, serverEditor } from "#lib/state/server-editor.svelte.ts";
import { goto } from "$app/navigation";
import { FilePicker } from "./editor-picker.svelte.ts";
import { rememberServer } from "./server-library.svelte.ts";

export interface WorkspaceOptions {
  version?: string;
  id: string;
  running: boolean;
  worlds?: boolean;
  onchanged?: () => void;
  expanded?: boolean;
  detached?: boolean;
  initialPath?: string;
}

interface Confirmation {
  label: string;
  message: string;
  action: () => Promise<void>;
}

const zipFilter = [{ name: "ZIP", extensions: ["zip"] }];

export class ServerWorkspace {
  readonly session;
  readonly drafts;
  readonly openedFolders = new SvelteSet<string>();
  readonly picker: FilePicker;
  private readonly tabViews = new Map<string, EditorTab>();
  readOnly = $derived.by(
    () => this.options().running || !this.session.writable || this.loadingFile,
  );
  private alive = false;
  private requestNumber = 0;
  folder = $state("");
  showTree = $state(true);
  loadingFile = $state(false);
  validating = $state(false);
  revision = $state(0);
  private disk = $state.raw<FileBuffer | null>(null);
  file = $derived.by(() => this.disk && (this.drafts.get(this.disk.path) ?? this.disk));
  private source = $derived(this.disk?.original);
  private original = $derived(this.source == null ? null : editorDocument(this.source));
  eol = $derived(this.original?.eol ?? "LF");
  dirty = $derived.by(() => this.file !== null && this.drafts.has(this.file.path));
  busy = $state(false);
  error = $state("");
  status = $state<MessageKey | null>(null);
  creating = $state(false);
  name = $state("");
  nameError = $state("");
  confirming = $state(false);
  pending = $state.raw<Confirmation | null>(null);
  copies = $state.raw<ServerBackup[]>([]);
  readingCopies = $state(false);
  copying = $state(false);
  copyError = $state("");
  private copiesRequest = 0;

  constructor(private readonly options: () => WorkspaceOptions) {
    this.session = serverEditor(options().id);
    this.drafts = this.session.drafts;
    this.picker = new FilePicker(this.session.id, () => [
      ...this.session.tabs.toReversed(),
      ...this.drafts.keys(),
    ]);
  }

  mount() {
    const { initialPath, detached } = this.options();
    let first = true;
    let openQueue = Promise.resolve();
    this.alive = true;
    const native = getCurrentWindow();
    const acquire = () => {
      if (this.options().worlds) return;
      if (first) {
        first = false;
        const path = this.session.selected || initialPath || [...this.drafts.keys()].at(-1);
        if (path) void this.openFile(path);
      } else {
        this.refresh();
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
          if (this.alive) this.error = serverError(err);
        });
    };
    const requests = detached
      ? listen("server-editor-open", drain)
          .then((stop) => {
            if (this.alive) drain();
            return stop;
          })
          .catch((err) => {
            this.error = serverError(err);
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
              this.error = serverError(err);
            }
          })
          .catch((err) => {
            this.error = serverError(err);
          })
      : null;
    return () => {
      this.alive = false;
      this.picker.close();
      detach();
      void requests?.then((stop) => stop?.());
      void closing?.then((stop) => stop?.());
    };
  }

  async confirm(action: () => Promise<void>) {
    if (!this.alive || !this.confirming || this.pending?.action !== action) return;
    await this.session.track(this.perform(action));
    return this.error;
  }

  private async perform(action: () => Promise<void>) {
    if (this.busy) return;
    this.busy = true;
    this.status = null;
    this.error = "";
    try {
      await action();
    } catch (err) {
      this.error = serverError(err);
    } finally {
      this.busy = false;
    }
  }

  private writable() {
    if (this.readOnly) throw new Error(t("workbench.stop"));
  }

  private async read(path: string) {
    const original = await readServerText(this.session.id, path);
    return { path, original, text: editorDocument(original).text };
  }

  refresh() {
    this.revision++;
    if (this.session.selected) void this.openFile(this.session.selected, true);
  }

  tabView(path: string) {
    const tab = this.tabViews.get(path) ?? {};
    // Keep only recent undo stacks. Draft text lives in the shared session.
    this.tabViews.delete(path);
    this.tabViews.set(path, tab);
    if (this.tabViews.size > 8) {
      const oldest = this.tabViews.keys().next().value;
      if (oldest) this.tabViews.delete(oldest);
    }
    return tab;
  }

  toggleFolder(path: string) {
    if (this.openedFolders.delete(path)) this.folder = parentFolder(path);
    else {
      this.openedFolders.add(path);
      this.folder = path;
    }
  }

  openPicked = (path: string) => {
    this.picker.close();
    if (this.alive && !this.busy) void this.openFile(path);
  };

  quickOpen = (event: KeyboardEvent) => {
    if (
      this.options().worlds ||
      event.shiftKey ||
      event.altKey ||
      !(event.ctrlKey || event.metaKey) ||
      event.isComposing ||
      event.defaultPrevented ||
      shortcutCode(event) !== "KeyP"
    )
      return;
    event.preventDefault();
    if (this.busy || document.querySelector("dialog[open]")) return;
    void this.picker.open();
  };

  shortcut = (event: KeyboardEvent) => {
    if (
      !this.options().expanded ||
      (!event.ctrlKey && !event.metaKey) ||
      event.defaultPrevented ||
      event.isComposing ||
      event.altKey ||
      this.creating ||
      this.confirming ||
      this.picker.visible ||
      document.querySelector("dialog[open]")
    )
      return;
    const { selected, tabs } = this.session;
    const code = shortcutCode(event);
    if (code === "KeyB") {
      event.preventDefault();
      this.showTree = !this.showTree;
    } else if (code === "KeyN") {
      event.preventDefault();
      this.beginCreate();
    } else if (code === "KeyW" && selected) {
      event.preventDefault();
      if (!this.busy) this.closeTab(selected);
    } else if (["Tab", "PageUp", "PageDown"].includes(code) && tabs.length) {
      event.preventDefault();
      if (this.busy) return;
      const step = event.shiftKey || code === "PageUp" ? -1 : 1;
      const path = tabs.at((tabs.indexOf(selected) + step) % tabs.length);
      if (path) void this.openFile(path);
    }
  };

  private selectTab(path: string) {
    if (this.options().expanded && !this.session.tabs.includes(path)) this.session.tabs.push(path);
    this.session.selected = path;
  }

  async openFile(path: string, refresh = false) {
    if (!path) return;
    if (!refresh) {
      this.folder = parentFolder(path);
      if (this.options().expanded) {
        for (let folder = this.folder; folder; folder = parentFolder(folder))
          this.openedFolders.add(folder);
      }
      if (this.session.selected === path && (this.disk || this.loadingFile) && !this.error) return;
    }
    const request = ++this.requestNumber;
    this.selectTab(path);
    const draft = this.drafts.get(path);
    if (draft || this.disk?.path !== path) this.disk = draft ?? null;
    this.error = "";
    this.status = null;
    this.loadingFile = !draft;
    if (draft) return;
    try {
      const loaded = await this.read(path);
      if (request === this.requestNumber && this.alive) this.disk = loaded;
    } catch (err) {
      if (request === this.requestNumber && this.alive) {
        this.disk = null;
        this.error = serverError(err);
      }
    } finally {
      if (request === this.requestNumber) this.loadingFile = false;
    }
  }

  async openEditor(path: string, windowed: boolean) {
    const { id, detached } = this.options();
    try {
      await this.session.finish();
      if (!this.alive) return;
      if (windowed && !detached) await invoke("open_server_editor", { id, path });
      else if (!this.options().expanded) await goto(editorUrl(id, path));
    } catch (err) {
      this.error = serverError(err);
    }
  }

  private async forgetDraft(draft: FileBuffer) {
    if (this.readOnly || this.drafts.get(draft.path) !== draft) return false;
    this.session.update(draft.path, null);
    try {
      await this.session.flush();
      return !this.drafts.has(draft.path);
    } catch (error) {
      if (!this.drafts.has(draft.path)) this.session.update(draft.path, draft);
      throw error;
    }
  }

  private async removeTab(path: string) {
    const { tabs } = this.session;
    const index = tabs.indexOf(path);
    if (index >= 0) tabs.splice(index, 1);
    this.tabViews.delete(path);
    if (this.session.selected !== path) return;
    const next = this.options().expanded && tabs[Math.min(index, tabs.length - 1)];
    if (next) await this.openFile(next);
    else {
      this.requestNumber++;
      this.loadingFile = false;
      this.session.selected = "";
      this.disk = null;
      this.error = "";
      this.status = null;
    }
  }

  closeTab(path: string) {
    const draft = this.drafts.get(path);
    if (!draft) return void this.removeTab(path);
    if (this.readOnly) return;
    this.ask(t("workbench.discard"), t("workbench.discardAsk", { path }), async () => {
      if (await this.forgetDraft(draft)) await this.removeTab(path);
    });
  }

  edit(text: string) {
    if (!this.file || this.readOnly || this.busy) return;
    this.status = null;
    const changed = { ...this.file, text };
    if (this.original?.text === text) {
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
        const text = editorContents(current.text, current.original);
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
    if (this.readOnly || this.busy || this.validating) return;
    this.name = "";
    this.nameError = "";
    this.creating = true;
  }

  async createFile() {
    if (this.readOnly || this.busy || this.validating) return;
    const filename = this.name.trim();
    const path = childPath(this.folder, filename);
    if (
      !filename ||
      /[/\\]/.test(filename) ||
      [...this.drafts.keys()].some((draft) => draft.toLowerCase() === path.toLowerCase())
    ) {
      this.nameError = t("workbench.invalidPath");
      return;
    }
    this.validating = true;
    this.nameError = "";
    try {
      await validateNewServerFile(this.session.id, path);
    } catch (error) {
      this.nameError = serverError(error);
      return;
    } finally {
      this.validating = false;
    }
    if (
      !this.alive ||
      !this.creating ||
      this.readOnly ||
      this.busy ||
      path !== childPath(this.folder, this.name.trim()) ||
      this.drafts.has(path)
    )
      return;
    this.requestNumber++;
    const next = { path, original: null, text: "" };
    this.session.update(next.path, next);
    this.selectTab(next.path);
    this.disk = next;
    this.creating = false;
    this.status = null;
    this.error = "";
  }

  private ask(label: string, message: string, action: () => Promise<void>) {
    this.error = "";
    this.pending = { label, message, action };
    this.confirming = true;
  }

  discard() {
    const current = this.file;
    if (!current) return;
    this.ask(
      t("workbench.discard"),
      t("workbench.discardAsk", { path: current.path }),
      async () => {
        // Keep the draft until its replacement has been read successfully.
        this.writable();
        if (this.drafts.get(current.path) !== current) return;
        const loaded = current.original === null ? null : await this.read(current.path);
        if (!(await this.forgetDraft(current))) return;
        if (!loaded) await this.removeTab(current.path);
        else if (this.disk?.path === current.path) this.disk = loaded;
        this.revision++;
      },
    );
  }

  private refreshAfterArchive() {
    this.requestNumber++;
    if (this.disk && !this.drafts.has(this.disk.path)) this.disk = null;
    this.folder = "";
    this.revision++;
    this.options().onchanged?.();
    if (this.options().worlds) void this.loadCopies();
  }

  async loadCopies() {
    const request = ++this.copiesRequest;
    this.readingCopies = true;
    this.copyError = "";
    try {
      const copies = await local.backups(this.session.id);
      if (request === this.copiesRequest) this.copies = copies;
    } catch (error) {
      if (request === this.copiesRequest) this.copyError = serverError(error);
    } finally {
      if (request === this.copiesRequest) this.readingCopies = false;
    }
  }

  async createCopy() {
    if (this.busy || this.readOnly || this.readingCopies) return;
    this.copying = true;
    try {
      await this.session.track(
        this.perform(async () => {
          await local.createBackup(this.session.id);
          await this.loadCopies();
          this.status = "workbench.backupCreated";
        }),
      );
    } finally {
      this.copying = false;
    }
  }

  private hasCopy(copy: ServerBackup) {
    return (
      copy.engine !== null && !this.readingCopies && !this.copyError && this.copies.includes(copy)
    );
  }

  askDeleteCopy(copy: ServerBackup, name: string) {
    if (this.busy || this.readOnly || !this.hasCopy(copy)) return;
    this.ask(t("workbench.deleteBackup"), t("workbench.trashBackup", { name }), async () => {
      if (!this.hasCopy(copy)) return;
      this.writable();
      await local.deleteBackup(this.session.id, copy.id);
      this.copiesRequest++;
      this.readingCopies = false;
      this.copies = this.copies.filter((item) => item.id !== copy.id);
    });
  }

  askRestoreCopy(copy: ServerBackup, name: string) {
    if (this.busy || this.readOnly || !this.hasCopy(copy)) return;
    this.ask(serverText("restoreCopy"), `${name}. ${serverText("restoreAsk")}`, async () => {
      if (!this.hasCopy(copy)) return;
      this.writable();
      const restored = await local.restore(this.session.id, copy.id);
      rememberServer(restored);
      this.refreshAfterArchive();
      this.status = "workbench.restored";
    });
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
      this.ask(t(label), message, async () => {
        this.writable();
        if (world) await invoke("server_reset_world", { id: this.session.id, template: path });
        else await invoke("server_import_zip", { id: this.session.id, path });
        this.refreshAfterArchive();
        this.status = world ? "workbench.restored" : "workbench.imported";
      });
    });
  }

  resetWorld() {
    this.ask(t("workbench.reset"), t("workbench.resetAsk"), async () => {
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
