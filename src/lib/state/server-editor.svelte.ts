import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { SvelteMap } from "svelte/reactivity";

export interface FileBuffer {
  path: string;
  original: string | null;
  text: string;
}

const STORE = "drafts";
let database: Promise<IDBDatabase> | undefined;
function openDatabase() {
  database ??= new Promise<IDBDatabase>((resolve, reject) => {
    const request = indexedDB.open("selene-server-editor", 1);
    request.onupgradeneeded = () => {
      request.result.createObjectStore(STORE, { keyPath: ["id", "path"] });
    };
    request.onsuccess = () => {
      const connection = request.result;
      connection.onversionchange = () => {
        connection.close();
        database = undefined;
      };
      connection.onclose = () => {
        database = undefined;
      };
      resolve(connection);
    };
    request.onerror = () => reject(request.error);
  }).catch((error) => {
    database = undefined;
    throw error;
  });
  return database;
}

function serverRange(id: string) {
  return IDBKeyRange.bound([id], [id, []]);
}

function committed(tx: IDBTransaction) {
  return new Promise<void>((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onabort = () => reject(tx.error ?? new Error("Draft transaction aborted"));
    tx.onerror = () => reject(tx.error);
  });
}

const sessions = new Map<string, EditorSession>();

export function serverEditor(id: string) {
  let session = sessions.get(id);
  if (!session) {
    session = new EditorSession(id);
    sessions.set(id, session);
  }
  return session;
}

export async function finishServerEdits() {
  await Promise.all(Array.from(sessions.values(), (session) => session.finish()));
}

export async function clearServerEditorState(id: string) {
  const session = sessions.get(id);
  await session?.finish();
  const db = await openDatabase();
  const tx = db.transaction(STORE, "readwrite");
  tx.objectStore(STORE).delete(serverRange(id));
  await committed(tx);
  session?.drafts.clear();
  sessions.delete(id);
}

class EditorSession {
  readonly drafts = new SvelteMap<string, FileBuffer>();
  writable = $state(false);
  restored = $state(false);
  failed = $state(false);
  tabs = $state<string[]>([]);
  selected = $state("");
  private changed = new Set<string>();
  private timer?: ReturnType<typeof setTimeout>;
  private writes = Promise.resolve();
  private operation: Promise<void> = Promise.resolve();

  constructor(readonly id: string) {}

  update(path: string, value: FileBuffer | null) {
    if (value) this.drafts.set(path, value);
    else this.drafts.delete(path);
    this.changed.add(path);
    clearTimeout(this.timer);
    this.timer = setTimeout(() => {
      void this.flush().catch(() => {});
    }, 180);
  }

  flush(): Promise<void> {
    clearTimeout(this.timer);
    // Keep an edit made during a transaction queued for the following write.
    this.writes = this.writes
      .catch(() => {})
      .then(async () => {
        if (!this.changed.size) return;
        const changes = this.changed;
        this.changed = new Set();
        try {
          const db = await openDatabase();
          const tx = db.transaction(STORE, "readwrite");
          const store = tx.objectStore(STORE);
          for (const path of changes) {
            const draft = this.drafts.get(path);
            if (draft) store.put({ id: this.id, ...draft });
            else store.delete([this.id, path]);
          }
          await committed(tx);
          this.failed = false;
        } catch (error) {
          for (const path of changes) this.changed.add(path);
          this.failed = true;
          throw error;
        }
      });
    return this.writes;
  }

  async finish() {
    await this.operation;
    await this.flush();
  }

  track(task: Promise<void>) {
    this.operation = Promise.all([this.operation, task.catch(() => {})]).then(() => {});
    return task;
  }

  // Only the foreground window may change a draft. The next owner reads committed
  // drafts after the previous window has finished saving and released its lock.
  attach(onAcquire: () => void) {
    const lockName = `selene-editor:${this.id}`;
    const handoff = new BroadcastChannel(lockName);
    let attached = true;
    let focused = false;
    let controller: AbortController | undefined;
    let release: (() => void) | undefined;
    const acquire = () => {
      if (!attached || !focused || controller) return;
      controller = new AbortController();
      const signal = controller.signal;
      if (!navigator.locks) {
        this.failed = true;
        return;
      }
      void navigator.locks
        .request(lockName, { signal }, async () => {
          await this.finish();
          const db = await openDatabase();
          const req = db.transaction(STORE).objectStore(STORE).getAll(serverRange(this.id));
          const values = await new Promise<FileBuffer[]>((resolve, reject) => {
            req.onsuccess = () => resolve(req.result);
            req.onerror = () => reject(req.error);
          });
          if (!attached || signal.aborted) return;
          this.drafts.clear();
          for (const { path, original, text } of values)
            this.drafts.set(path, { path, original, text });
          this.writable = true;
          this.restored = true;
          this.failed = false;
          const released = new Promise<void>((resolve) => {
            release = resolve;
          });
          onAcquire();
          await released;
          await this.finish();
        })
        .catch(() => {
          if (!signal.aborted || this.changed.size) this.failed = true;
        })
        .finally(() => {
          controller = undefined;
          release = undefined;
          if (!this.failed && attached && focused) acquire();
        });
    };
    const relinquish = () => {
      this.writable = false;
      controller?.abort();
      release?.();
      // WebView can report focus before Windows switches foreground windows.
      // Ask the other editor to check again. The lock still guards the pending write.
      if (focused) handoff.postMessage("recheck");
      focused = false;
    };
    const changeFocus = (active: boolean) => {
      if (!attached) return;
      if (!active) return relinquish();
      focused = true;
      acquire();
    };
    // Both events can arrive during an editor handoff. The foreground window
    // owns the draft even when Windows keeps painting both backdrops as active.
    let focusCheck = 0;
    const refreshFocus = () => {
      if (!attached) return;
      const sequence = ++focusCheck;
      void invoke<boolean>("server_editor_is_focused")
        .then((active) => {
          if (sequence === focusCheck) changeFocus(active);
        })
        .catch(() => {
          if (attached && sequence === focusCheck) {
            changeFocus(false);
            this.failed = true;
          }
        });
    };
    handoff.onmessage = refreshFocus;
    window.addEventListener("focus", refreshFocus);
    window.addEventListener("blur", refreshFocus);
    const subscription = getCurrentWindow().onFocusChanged(refreshFocus);
    void subscription.then(refreshFocus, refreshFocus);
    return () => {
      attached = false;
      window.removeEventListener("focus", refreshFocus);
      window.removeEventListener("blur", refreshFocus);
      relinquish();
      handoff.close();
      void subscription.then((stop) => stop()).catch(() => {});
    };
  }
}
