import { serverError } from "#lib/i18n/local-servers.ts";
import { type Engine, engines, type LocalServer, local } from "#lib/local-servers.ts";
import { installServer, rememberServer, serverLibrary } from "./server-library.svelte.ts";

export const engineOptions = (Object.keys(engines) as Engine[]).map((value) => ({
  value,
  label: engines[value],
}));

// A save can outlive its dialog. Only the latest save may update the library.
const pendingSettings = new Map<string, symbol>();

export class ServerForm {
  open = $state(false);
  editing = $state<string>();
  saving = $state(false);
  error = $state("");
  name = $state("");
  engine = $state<Engine>("vanilla");
  version = $state("");
  versions = $state.raw<string[]>([]);
  versionsLoading = $state(false);
  versionError = $state("");
  port = $state(25565);
  memoryMb = $state(2048);
  maxMemory = $state(65536);
  consent = $state(false);

  defaultName = $derived(
    this.version
      ? this.engine === "vanilla"
        ? this.version
        : `${engines[this.engine]} ${this.version}`
      : "",
  );
  versionOptions = $derived(this.versions.map((value) => ({ value, label: value })));
  canSubmit = $derived(
    this.editing
      ? !!this.name.trim()
      : this.consent && this.versions.includes(this.version) && !serverLibrary.installing,
  );

  private request = 0;
  private memoryRequest?: Promise<void>;
  private disposed = false;

  close() {
    this.request++;
    this.open = false;
    this.saving = false;
  }

  dispose() {
    this.disposed = true;
    this.close();
  }

  private readMemoryLimit() {
    this.memoryRequest ??= local
      .memoryLimit()
      .then((total) => {
        if (this.disposed || total <= 0) return;
        this.maxMemory = Math.min(65536, total);
        if (this.open && !this.editing && this.maxMemory <= 4096 && this.memoryMb === 2048)
          this.memoryMb = 1024;
      })
      .catch(() => {
        this.memoryRequest = undefined;
      });
  }

  show(server?: LocalServer) {
    this.request++;
    this.readMemoryLimit();
    this.editing = server?.id;
    this.name = server?.name ?? "";
    this.port = server?.port ?? 25565;
    this.memoryMb = server?.memoryMb ?? (this.maxMemory <= 4096 ? 1024 : 2048);
    this.consent = false;
    this.error = "";
    serverLibrary.installError = "";
    this.open = true;
    if (server) return;
    while (this.port < 65535 && serverLibrary.servers.some((item) => item.port === this.port))
      this.port++;
    return this.loadVersions(this.engine);
  }

  async loadVersions(chosen: Engine) {
    const request = ++this.request;
    this.engine = chosen;
    this.versions = [];
    this.versionsLoading = true;
    this.versionError = "";
    try {
      const result = await local.versions(chosen);
      if (request !== this.request || !this.open) return;
      this.versions = result;
      if (!result.includes(this.version)) this.version = result[0] ?? "";
    } catch (err) {
      if (request === this.request && this.open) this.versionError = serverError(err);
    } finally {
      if (request === this.request) this.versionsLoading = false;
    }
  }

  async submit() {
    if (!this.open || this.saving || !this.canSubmit) return;
    const name = this.name.trim();
    if (!this.editing) {
      this.open = false;
      // The library owns installation so it can finish after navigation.
      await installServer({
        name: name || this.defaultName,
        engine: this.engine,
        version: this.version,
        port: this.port,
        memoryMb: this.memoryMb,
        acceptEula: this.consent,
      });
      return;
    }
    const request = ++this.request;
    const id = this.editing;
    const save = Symbol();
    pendingSettings.set(id, save);
    this.saving = true;
    this.error = "";
    try {
      const server = await local.configure(id, name, this.port, this.memoryMb);
      if (pendingSettings.get(id) !== save) return;
      if (serverLibrary.servers.some((item) => item.id === id)) rememberServer(server);
      if (request === this.request) this.open = false;
    } catch (err) {
      if (request === this.request) this.error = serverError(err);
    } finally {
      if (pendingSettings.get(id) === save) pendingSettings.delete(id);
      if (request === this.request) this.saving = false;
    }
  }
}
