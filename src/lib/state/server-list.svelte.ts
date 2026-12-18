import { untrack } from "svelte";
import { api, isCommandError, type Server } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { t } from "#lib/i18n/index.svelte.ts";

type Action = "add" | "edit" | "remove";

export class ServerListState {
  servers = $state.raw<Server[] | null>(null);
  error = $state("");
  changed = $state(false);
  saving = $state(false);
  open = $state(false);
  action = $state<Action>("add");
  name = $state("");
  address = $state("");
  private target: Server | null = null;
  private revision = 0;
  private active = true;

  constructor(
    private readonly instanceId: string,
    readonly busy: boolean,
  ) {}

  get canChange() {
    return this.active && !this.busy && !this.saving && !this.changed && this.servers !== null;
  }

  connect() {
    this.active = true;
    untrack(() => void this.load());
    return () => {
      this.active = false;
      this.revision++;
    };
  }

  async load() {
    if (!this.active || this.saving) return;
    const revision = ++this.revision;
    this.servers = null;
    this.open = false;
    this.changed = false;
    this.error = "";
    try {
      const servers = await api.servers(this.instanceId);
      if (revision === this.revision) this.servers = servers;
    } catch (error) {
      if (revision === this.revision) this.error = describeError(error);
    }
  }

  show(action: "add"): void;
  show(action: "edit" | "remove", target: Server): void;
  show(action: Action, target: Server | null = null) {
    if (!this.canChange || this.open) return;
    if (action !== "add" && (!target || !this.servers?.includes(target))) return;
    this.action = action;
    this.target = target;
    this.name = target?.name ?? "";
    this.address = target?.address ?? "";
    this.error = "";
    this.open = true;
  }

  async submit() {
    const servers = this.servers;
    const target = this.target;
    if (!this.canChange || !this.open || !servers) return;
    // The game allows duplicate names and addresses. Only change the selected row.
    const index = target ? servers.indexOf(target) : servers.length;
    if (index < 0) return;
    const next = [...servers];
    if (this.action === "remove") {
      next.splice(index, 1);
    } else {
      const address = this.address.trim();
      if (!address) return;
      next[index] = {
        name: this.name.trim() || t("servers.namePlaceholder"),
        address,
        icon: target?.address === address ? target.icon : null,
      };
    }
    this.saving = true;
    this.error = "";
    try {
      await api.saveServers(this.instanceId, next, servers);
      if (!this.active) return;
      this.servers = next;
      this.open = false;
    } catch (error) {
      if (!this.active) return;
      this.changed =
        isCommandError(error) &&
        (error.kind === "serverListChanged" || error.kind === "invalidServerList");
      this.error = describeError(error);
    } finally {
      this.saving = false;
    }
  }
}
