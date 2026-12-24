import { SvelteMap, SvelteSet } from "svelte/reactivity";
import {
  api,
  type CopyProgress,
  type ErrorKind,
  type ExternalInstance,
  type Instance,
  type InstanceInventory,
  type InstanceRef,
  isCommandError,
} from "#lib/api.ts";

interface CopyStep {
  item: ExternalInstance;
  number: number;
  total: number;
}

interface Removal {
  item: ExternalInstance;
  local: InstanceRef;
}

export class ExternalImports {
  #open = $state(false);
  scanning = $state(false);
  scanError = $state<ErrorKind | null>(null);
  #listing = $state.raw<ExternalInstance[] | null>(null);
  readonly items = $derived(this.#listing ?? []);
  readonly loading = $derived(this.scanning && this.#listing === null);
  skipped = $state(0);
  readonly inventories = new SvelteMap<string, InstanceInventory | null>();
  readonly selected = new SvelteSet<string>();
  readonly selectedBytes = $derived.by(() => {
    let bytes = 0;
    for (const id of this.selected) {
      const inventory = this.inventories.get(id);
      if (!inventory) return null;
      bytes += inventory.bytes;
    }
    return bytes;
  });
  readonly copied = new SvelteMap<string, Pick<Instance, "id" | "createdAt" | "name">>();
  readonly failures = new SvelteMap<string, ErrorKind>();
  readonly recycled = new SvelteSet<string>();
  readonly recycleFailures = new SvelteSet<string>();
  readonly available = $derived(this.items.filter((item) => this.canCopy(item)));
  current = $state.raw<CopyStep | null>(null);
  progress = $state.raw<CopyProgress | null>(null);
  removal = $state.raw<Removal | null>(null);
  recycling = $state(false);
  #request = 0;
  #firstResults = true;
  readonly #add: (instance: Instance) => void;

  constructor(add: (instance: Instance) => void) {
    this.#add = add;
  }

  get open() {
    return this.#open;
  }

  set open(value: boolean) {
    if (value === this.#open || this.current || this.recycling) return;
    this.#open = value;
    if (!value) {
      this.#request++;
      if (this.scanning || this.inventories.size < this.items.length) {
        void api.stopInstanceScan().catch(() => undefined);
      }
      this.scanning = false;
      this.removal = null;
    }
  }

  canCopy(item: ExternalInstance) {
    return (
      !item.imported && !this.copied.has(item.id) && this.failures.get(item.id) !== "contentChanged"
    );
  }

  #clearResults() {
    this.#listing = null;
    this.skipped = 0;
    this.inventories.clear();
    this.failures.clear();
    this.copied.clear();
    this.recycled.clear();
    this.recycleFailures.clear();
  }

  async scan() {
    if (this.current || this.removal || this.scanning) return;
    if (!this.open) {
      this.#firstResults = true;
      this.selected.clear();
      this.#clearResults();
    }
    const request = ++this.#request;
    this.open = true;
    this.scanning = true;
    this.scanError = null;
    try {
      // Keep the previous rows stable until both the new list and its early measurements are ready.
      const early = new SvelteMap<string, InstanceInventory | null>();
      let visible: ReadonlySet<string> | undefined;
      const { instances, skipped } = await api.discoverInstances(({ id, inventory }) => {
        if (request !== this.#request || this.scanError) return;
        if (!visible) early.set(id, inventory);
        else if (visible.has(id)) this.inventories.set(id, inventory);
      });
      if (!this.open || request !== this.#request) return;
      this.#clearResults();
      this.#listing = instances.filter((item) => !item.imported);
      visible = new SvelteSet(this.items.map(({ id }) => id));
      for (const [id, inventory] of early) {
        if (visible.has(id)) this.inventories.set(id, inventory);
      }
      early.clear();
      this.skipped = skipped;
      const retained = this.#firstResults
        ? this.items
        : this.items.filter(({ id }) => this.selected.has(id));
      if (this.items.length) this.#firstResults = false;
      this.selected.clear();
      for (const item of retained) this.selected.add(item.id);
    } catch (error) {
      if (this.open && request === this.#request) {
        this.#clearResults();
        this.scanError = isCommandError(error) ? error.kind : "core";
      }
    } finally {
      if (request === this.#request) this.scanning = false;
    }
  }

  selectAll(checked: boolean) {
    if (this.current || this.scanning || this.removal) return;
    this.selected.clear();
    if (checked) {
      for (const item of this.available) this.selected.add(item.id);
    }
  }

  async copy(only?: string) {
    if (!this.open || this.scanning || this.current || this.removal) return;
    const queue = this.available.filter(
      ({ id }) => this.selected.has(id) && (only === undefined || id === only),
    );
    for (const [index, item] of queue.entries()) {
      const step = { item, number: index + 1, total: queue.length };
      this.current = step;
      this.failures.delete(item.id);
      try {
        const instance = await api.importExternalInstance(item.id, (progress) => {
          // A previous channel can still deliver a final update, even after a retry.
          if (this.current === step) this.progress = progress;
        });
        this.#add(instance);
        const { id, createdAt, name } = instance;
        this.copied.set(item.id, { id, createdAt, name });
        this.selected.delete(item.id);
      } catch (error) {
        const kind = isCommandError(error) ? error.kind : "core";
        this.failures.set(item.id, kind);
        if (kind === "contentChanged") this.selected.delete(item.id);
      } finally {
        this.current = null;
        this.progress = null;
      }
    }
  }

  canRecycle(item: ExternalInstance) {
    return (
      this.open &&
      !item.shared &&
      this.copied.has(item.id) &&
      !this.recycled.has(item.id) &&
      this.inventories.get(item.id)?.removable === true
    );
  }

  requestRemoval(item: ExternalInstance) {
    if (this.current || this.scanning || this.removal || !this.items.includes(item)) return;
    const local = this.copied.get(item.id);
    if (local && this.canRecycle(item)) this.removal = { item, local };
  }

  cancelRemoval() {
    if (!this.recycling) this.removal = null;
  }

  async confirmRemoval() {
    const pending = this.removal;
    if (!pending || this.recycling) return;
    const { item, local } = pending;
    if (!this.canRecycle(item) || this.copied.get(item.id) !== local) {
      this.cancelRemoval();
      return;
    }
    this.recycling = true;
    this.recycleFailures.delete(item.id);
    try {
      await api.recycleExternalInstance(item.id, local, (progress) => {
        if (this.removal === pending) this.progress = progress;
      });
      this.recycled.add(item.id);
    } catch {
      this.recycleFailures.add(item.id);
    } finally {
      this.progress = null;
      this.recycling = false;
      this.removal = null;
    }
  }
}
