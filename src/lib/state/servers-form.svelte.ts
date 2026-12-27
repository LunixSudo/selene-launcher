import { availableName } from "#lib/available-name.ts";
import { serverError } from "#lib/i18n/local-servers.ts";
import {
  type Engine,
  engines,
  type LocalServer,
  local,
  type ServerArchive,
  supportsPlugins,
} from "#lib/local-servers.ts";
import {
  changeServer,
  installServer,
  type NewServer,
  rememberServer,
  serverLibrary,
} from "./server-library.svelte.ts";
import { settings } from "./settings.svelte.ts";

export const engineOptions = (Object.keys(engines) as Engine[]).map((value) => ({
  value,
  label: engines[value],
}));

// A save can finish after its dialog closes. Only the latest save can update the library.
const pendingSettings = new Map<string, symbol>();

export class ServerForm {
  open = $state(false);
  editing = $state<string>();
  archive = $state.raw<ServerArchive>();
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
  includePaper = $state(false);
  private paperVersions = $state.raw<string[]>([]);
  supportsPaper = $derived(
    !this.changing &&
      !this.editing &&
      !this.archive &&
      supportsPlugins(this.engine) &&
      this.paperVersions.includes(this.version),
  );

  defaultName = $derived(
    this.version
      ? this.engine === "vanilla"
        ? this.version
        : `${engines[this.engine]} ${this.version}`
      : "",
  );
  requestedName = $derived(this.name.trim() || (this.editing ? "" : this.defaultName));
  resolvedName = $derived(
    this.open && !this.changing
      ? availableName(this.requestedName, serverLibrary.servers, this.editing)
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
        : this.consent &&
          !this.versionsLoading &&
          this.versions.includes(this.version) &&
          (!this.archive?.engine ||
            (this.engine === this.archive.engine && this.version === this.archive.version)) &&
          !serverLibrary.installing,
  );

  private request = 0;
  private defaultMemory = false;
  private keepVersion = false;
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
        if (this.open && this.defaultMemory && this.maxMemory <= 4096 && this.memoryMb === 2048)
          this.memoryMb = 1024;
      })
      .catch(() => {
        this.memoryRequest = undefined;
      });
  }

  retryInstallation() {
    const draft = serverLibrary.failure?.draft;
    if (!draft || this.disposed || this.open || this.saving || serverLibrary.installing) return;
    if (!("id" in draft)) return this.show(draft);
    const current = serverLibrary.servers.find((item) => item.id === draft.id);
    if (!current) return;
    return this.change(current, draft.engine, draft.version);
  }

  change(server: LocalServer, engine: Engine = server.engine, retryVersion?: string) {
    if (serverLibrary.installing || this.saving) return;
    this.changing = server;
    this.archive = undefined;
    this.editing = undefined;
    this.defaultMemory = false;
    this.engine = engine;
    this.keepVersion = retryVersion !== undefined;
    this.version = retryVersion ?? server.version;
    this.error = "";
    this.open = true;
    return this.loadVersions(engine);
  }

  chooseVersion(version: string) {
    if (this.changing) this.consent = false;
    this.version = version;
  }

  importArchive(archive: ServerArchive) {
    return this.show(undefined, archive);
  }

  show(server?: LocalServer | NewServer, archive?: ServerArchive) {
    this.changing = undefined;
    this.older = [];
    this.request++;
    this.defaultMemory = !server;
    this.readMemoryLimit();
    this.editing = server && "id" in server ? server.id : undefined;
    this.archive = server && "archive" in server ? server.archive : archive;
    this.includePaper =
      server && "paperCompletions" in server
        ? !!server.paperCompletions
        : settings.installPaperCompletions;
    this.keepVersion = (!!server && !this.editing) || !!this.archive;
    this.name = server?.name ?? archive?.name ?? "";
    this.port = server?.port ?? 25565;
    this.memoryMb = server?.memoryMb ?? (this.maxMemory <= 4096 ? 1024 : 2048);
    this.consent = false;
    this.error = "";
    this.open = true;
    if (this.editing) return;
    if (server) {
      this.engine = server.engine;
      this.version = server.version;
      return this.loadVersions(server.engine);
    }
    while (this.port < 65535 && serverLibrary.servers.some((item) => item.port === this.port))
      this.port++;
    if (archive) {
      this.engine = archive.engine ?? "vanilla";
      this.version = archive.version ?? "";
    }
    return this.loadVersions(this.engine);
  }

  async loadVersions(chosen: Engine) {
    const request = ++this.request;
    const server = this.changing;
    if (server) this.consent = false;
    if (chosen !== this.engine) {
      this.keepVersion = !!this.archive;
      if (this.archive) this.version = "";
    }
    this.engine = chosen;
    this.versions = [];
    this.paperVersions = [];
    this.versionsLoading = true;
    this.versionError = "";
    try {
      const [{ versions: result, older }, paperVersions] = await Promise.all([
        server
          ? local.changeChoices(server.id, chosen)
          : local.versions(chosen).then((versions) => ({ versions, older: [] })),
        supportsPlugins(chosen) && !server && !this.archive
          ? local
              .paperBuilds()
              .then((items) =>
                items.filter(([engine]) => engine === chosen).map(([, version]) => version),
              )
              .catch(() => [])
          : [],
      ]);
      if (request !== this.request || !this.open) return;
      this.versions = result;
      this.paperVersions = paperVersions;
      this.older = older;
      if (!this.keepVersion && !result.includes(this.version))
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
    const name = this.resolvedName;
    if (!this.editing) {
      this.open = false;
      // The library runs the installation so it can finish after the user leaves this page.
      await installServer({
        name,
        engine: this.engine,
        version: this.version,
        port: this.port,
        memoryMb: this.memoryMb,
        acceptEula: this.consent,
        ...(this.supportsPaper && { paperCompletions: this.includePaper }),
        ...(this.archive && { archive: this.archive }),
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
