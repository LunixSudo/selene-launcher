import { serverError } from "#lib/i18n/local-servers.ts";
import { readServerText, writeServerText } from "#lib/server-files.ts";
import { packProperties, readResourcePack, supportsRequiredPack } from "#lib/server-properties.ts";

export interface ResourcePackOptions {
  id: string;
  version: string;
  running: boolean;
}

const path = "server.properties";

export class ServerResourcePack {
  private original = $state<string | null>(null);
  url = $state("");
  sha1 = $state("");
  required = $state(false);
  error = $state("");
  busy = $state(false);
  saved = $state(false);
  supportsRequired = $derived.by(() => supportsRequiredPack(this.options().version));
  disabled = $derived.by(() => this.busy || this.options().running || this.original === null);

  constructor(private readonly options: () => ResourcePackOptions) {}

  loadIfNeeded() {
    if (this.original === null) void this.read();
  }

  private loadProperties(text: string) {
    const pack = readResourcePack(text);
    this.original = text;
    this.url = pack.url;
    this.sha1 = pack.sha1;
    this.required = pack.required;
  }

  async read() {
    if (this.busy) return;
    this.busy = true;
    this.error = "";
    this.saved = false;
    try {
      this.loadProperties(await readServerText(this.options().id, path));
    } catch (err) {
      this.error = serverError(err);
    } finally {
      this.busy = false;
    }
  }

  async save() {
    if (this.disabled || this.original === null) return;
    this.busy = true;
    this.error = "";
    this.saved = false;
    try {
      const text = packProperties(this.original, {
        url: this.url,
        sha1: this.sha1,
        required: this.required && this.supportsRequired,
      });
      await writeServerText(this.options().id, path, this.original, text);
      this.loadProperties(text);
      this.saved = true;
    } catch (err) {
      this.error = serverError(err);
    } finally {
      this.busy = false;
    }
  }
}
