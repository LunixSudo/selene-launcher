import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { editorContents, editorDocument } from "#lib/editor-document.ts";
import { t } from "#lib/i18n/index.svelte.ts";

interface DocumentSnapshot {
  name: string;
  text: string;
  readOnly: boolean;
}

function editMessage(error: unknown) {
  switch (error) {
    case "editConflict":
    case "readOnly":
    case "fileTooLarge":
    case "invalidPath":
      return t(`workbench.${error}`);
    default:
      return t("errors.io");
  }
}

export class FileEditor {
  file = $state.raw<DocumentSnapshot>();
  text = $state("");
  saved = $derived(editorDocument(this.file?.text ?? ""));
  dirty = $derived(this.text !== this.saved.text);
  error = $state("");
  busy = $state(false);
  loading = $state(false);
  confirm = $state<"reload" | "close" | null>(null);
  listening = $state(false);

  mount = () => {
    const app = getCurrentWindow();
    const subscription = app.onCloseRequested((event) => {
      if (!this.dirty && !this.busy) return;
      event.preventDefault();
      if (!this.busy) this.confirm = "close";
    });
    let mounted = true;
    void subscription
      .then((stop) => {
        if (!mounted) {
          stop();
          return;
        }
        this.listening = true;
        void this.load();
      })
      .catch(() => {
        this.error = t("errors.io");
      });
    return () => {
      mounted = false;
      if (this.listening) void subscription.then((stop) => stop());
    };
  };

  async load() {
    if (this.busy) return;
    this.busy = true;
    this.loading = true;
    this.error = "";
    try {
      this.file = await invoke<DocumentSnapshot>("read_editor_file");
      this.text = this.saved.text;
    } catch (error) {
      this.error = editMessage(error);
    } finally {
      this.busy = false;
      this.loading = false;
    }
  }

  reload = () => {
    if (!this.listening) {
      location.reload();
    } else if (this.dirty) {
      this.confirm = "reload";
    } else {
      void this.load();
    }
  };

  save = async () => {
    const file = this.file;
    if (!this.dirty || this.busy || !file || file.readOnly) return;
    this.busy = true;
    this.error = "";
    const text = editorContents(this.text, file.text);
    try {
      await invoke("save_editor_file", { original: file.text, text });
      this.file = { ...file, text };
    } catch (error) {
      this.error = editMessage(error);
    } finally {
      this.busy = false;
    }
  };

  discard = async () => {
    if (this.confirm === "close") await getCurrentWindow().destroy();
    else if (this.confirm === "reload") await this.load();
  };
}
