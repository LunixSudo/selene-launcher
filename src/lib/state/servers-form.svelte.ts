import { serverError } from "#lib/i18n/local-servers.ts";
import {
  type Engine,
  engines,
  type LocalServer,
  local,
  supportsPlugins,
} from "#lib/local-servers.ts";
import {
  changeServer,
  installServer,
  rememberServer,
  serverLibrary,
} from "./server-library.svelte.ts";

export const engineOptions = (Object.keys(engines) as Engine[]).map((value) => ({
  value,
  label: engines[value],
}));

// A save can outlive its dialog. Only the latest save may update the library.
const pendingSettings = new Map<string, symbol>();

export class ServerForm {
  open = $state(false);
  editing = $state<string>();
  changing = $state.raw<LocalServer>();
  engine = $state<Engine>("vanilla");
  version = $state("");
  older = $state.raw<string[]>([]);
  downgrade = $derived(this.older.includes(this.version));
  replacesAddons = $derived(
    this.changing &&
      this.changing.engine !== "vanilla" &&
      !(
        supportsPlugins(this.engine) &&
        supportsPlugins(this.changing.engine) &&
        this.version === this.changing.version
      ),
  );
  saving = $state(false);
  error = $state("");
  name = $state("");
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
    this.changing
      ? !serverLibrary.installing &&
          !this.versionsLoading &&
          this.versions.includes(this.version) &&
          (this.version !== this.changing.version || this.engine !== this.changing.engine) &&
          (!this.downgrade || this.consent)
      : this.editing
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

  change(server: LocalServer, engine: Engine = server.engine) {
    if (serverLibrary.installing || this.saving) return;
    this.changing = server;
    this.editing = undefined;
    this.version = server.version;
    this.error = "";
    this.open = true;
    return this.loadVersions(engine);
  }

  chooseVersion(version: string) {
    if (this.changing) this.consent = false;
    this.version = version;
  }

  show(server?: LocalServer) {
    this.changing = undefined;
    this.older = [];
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
    const server = this.changing;
    if (server) this.consent = false;
    this.engine = chosen;
    this.versions = [];
    this.versionsLoading = true;
    this.versionError = "";
    try {
      const { versions: result, older } = server
        ? await local.changeChoices(server.id, chosen)
        : { versions: await local.versions(chosen), older: [] };
      if (request !== this.request || !this.open) return;
      this.versions = result;
      this.older = older;
      if (!result.includes(this.version))
        this.version =
          server && result.includes(server.version) ? server.version : (result[0] ?? "");
    } catch (err) {
      if (request === this.request && this.open) this.versionError = serverError(err);
    } finally {
      if (request === this.request) this.versionsLoading = false;
    }
  }

  async submit() {
    if (!this.open || this.saving || !this.canSubmit) return;
    if (this.changing) {
      const server = this.changing;
      const { engine, version, downgrade } = this;
      this.open = false;
      await changeServer(server, engine, version, downgrade);
      return;
    }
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
