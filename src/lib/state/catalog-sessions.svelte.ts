import { untrack } from "svelte";
import { SvelteMap } from "svelte/reactivity";
import { api, type ContentKind, type Source } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { local } from "#lib/local-servers.ts";
import { CatalogActions } from "./catalog-actions.svelte.ts";
import {
  CatalogJournal,
  type Destination,
  type Profile,
  type SavedQueue,
  type Server,
  sameDestination,
} from "./catalog-journal.ts";
import type { CatalogQueue } from "./catalog-queue.svelte.ts";
import { filesBusy, library, loadInstances } from "./instances.svelte.ts";
import { serverLibrary } from "./server-library.svelte.ts";
import { ServerDetails } from "./servers-details.svelte.ts";
import { toast } from "./toasts.svelte.ts";

type Owner = CatalogActions | ServerDetails;

interface Session {
  owner: Owner;
  queue: CatalogQueue;
  target: Destination;
  name: string;
}

function key(target: Destination) {
  return `${target.type}:${target.id}`;
}

function issue(title: string, body: string) {
  toast({ kind: "error", title, body });
}

function queueOf(owner: Owner) {
  return owner instanceof CatalogActions ? owner.queue : owner.installs;
}

function instanceTarget(
  { id, version, createdAt, loader }: Profile,
  world: string | null,
): Destination {
  return { type: "instance", id, version, createdAt, loader, world };
}

function serverTarget({ id, version, engine, build }: Server): Destination {
  return { type: "server", id, version, engine, build };
}

// A mounted page borrows its controller. Keep it until the last write finishes,
// even after navigation or when the main window runs in the background.
export class CatalogSessions {
  readonly active = new SvelteMap<string, Session>();
  readonly waiting = new SvelteMap<string, SavedQueue>();
  private readonly controllers = new Map<string, Session>();
  private readonly attached = new WeakSet<Owner>();
  private reading = $state(false);
  private readonly restoring = new Set<string>();
  private starting?: Promise<void>;
  private saveFailed = false;

  constructor(private readonly journal = new CatalogJournal()) {}

  get progressing() {
    return Array.from(this.active.values()).some(({ queue }) => queue.progressing);
  }

  get decision() {
    return Array.from(this.active.values()).find(({ queue }) => !!queue.preview);
  }

  start(games: Promise<void>) {
    if (!this.starting) {
      this.reading = true;
      this.starting = this.load(games);
    }
    return this.starting;
  }

  private async load(games: Promise<void>) {
    try {
      const saved = await this.journal.read();
      for (const entry of saved) this.waiting.set(key(entry.target), entry);
      this.reading = false;
      await games;
      if (saved.some(({ target }) => target.type === "instance")) await loadInstances();
      for (const entry of saved) void this.resume(entry);
    } catch {
      issue(t("downloads.title"), t("catalog.restoreFailed"));
    } finally {
      this.reading = false;
    }
  }

  async resume(entry: SavedQueue) {
    const { target } = entry;
    const id = key(target);
    if (this.waiting.get(id) !== entry || this.restoring.has(id)) return;
    this.restoring.add(id);
    try {
      if (target.type === "instance") {
        if (library.loadError) await loadInstances();
        if (library.loadError) throw library.loadError;
        const instance = library.byId.get(target.id);
        if (!instance || !sameDestination(target, instanceTarget(instance, null))) {
          this.discard(entry);
          issue(t("downloads.title"), t("errors.contentChanged"));
          return;
        }
        if (filesBusy(target.id, false)) throw { kind: "gameRunning", message: "Instance busy" };
        if (target.world && !(await api.worlds(target.id)).some((w) => w.folder === target.world)) {
          entry = this.dropWorld(entry);
        }
        const first = entry.items[0];
        if (!first || this.waiting.get(id) !== entry) return;
        const owner = this.instance(
          instance,
          first.kind,
          entry.target.type === "instance" ? entry.target.world : null,
          first.source,
          () => {},
          false,
        );
        this.restore(entry, owner);
      } else {
        const server = (await local.list()).find((item) => item.id === target.id);
        if (this.waiting.get(id) !== entry) return;
        if (!server || !sameDestination(target, serverTarget(server))) {
          this.discard(entry);
          issue(t("downloads.title"), t("errors.contentChanged"));
          return;
        }
        const owner = this.server(server, false);
        if (!this.attached.has(owner)) owner.output.show(false);
        try {
          await owner.load(true);
          if (this.waiting.get(id) !== entry) return;
          if (!owner.canRestoreQueue) throw { kind: "gameRunning", message: "Server busy" };
          this.restore(entry, owner);
        } finally {
          if (!owner.installs.active && !this.attached.has(owner)) this.remove(owner);
        }
      }
    } catch (error) {
      if (this.waiting.get(id) === entry) issue(t("downloads.title"), describeError(error));
    } finally {
      this.restoring.delete(id);
    }
  }

  private dropWorld(entry: SavedQueue): SavedQueue {
    const target = entry.target;
    if (target.type !== "instance" || this.waiting.get(key(target)) !== entry) return entry;
    const rest = {
      target: { ...target, world: null },
      items: entry.items.filter((item) => item.kind !== "dataPack"),
    };
    issue(t("downloads.title"), t("catalog.missingWorld"));
    if (rest.items.length) this.waiting.set(key(target), rest);
    else this.discard(entry);
    return rest;
  }

  private restore(entry: SavedQueue, owner: Owner) {
    const id = key(entry.target);
    if (this.waiting.get(id) !== entry) return;
    this.waiting.delete(id);
    if (owner instanceof CatalogActions && entry.target.type === "instance")
      owner.restore(entry.items, entry.target.world);
    else queueOf(owner).restore(entry.items);
  }

  discard(entry: SavedQueue) {
    const id = key(entry.target);
    if (this.waiting.get(id) !== entry) return;
    this.waiting.delete(id);
    this.changed();
  }

  instance(
    profile: Profile,
    kind: ContentKind,
    world: string | null,
    source: Source,
    onChange: () => void,
    attach = true,
  ) {
    const target = instanceTarget(profile, world);
    const previous = this.reuse(target);
    const id = target.id;
    const owner =
      previous instanceof CatalogActions
        ? previous
        : new CatalogActions(
            id,
            kind,
            world,
            onChange,
            source,
            (ownInstall) => {
              const profile = library.byId.get(id);
              return (
                filesBusy(id, ownInstall) ||
                this.reading ||
                this.waiting.has(key(target)) ||
                (library.loaded &&
                  (!profile || !sameDestination(target, instanceTarget(profile, null))))
              );
            },
            profile.loader?.loader,
          );
    if (!previous) this.watch(target, owner, library.byId.get(id)?.name ?? id);
    if (attach) {
      this.attached.add(owner);
      owner.onChange = onChange;
    }
    return owner;
  }

  server(server: Server & { name?: string }, attach = true) {
    const target = serverTarget(server);
    const previous = this.reuse(target);
    const owner =
      previous instanceof ServerDetails
        ? previous
        : new ServerDetails(
            target.id,
            server.engine,
            server.version,
            server.build,
            () => this.reading || this.waiting.has(key(target)),
          );
    if (!previous)
      this.watch(
        target,
        owner,
        server.name ?? serverLibrary.servers.find((s) => s.id === server.id)?.name ?? server.id,
      );
    if (attach) this.attached.add(owner);
    return owner;
  }

  private reuse(target: Destination) {
    const session = this.controllers.get(key(target));
    if (!session) return;
    if (sameDestination(target, session.target)) return session.owner;
    session.queue.cancelPending();
    return undefined;
  }

  private remove(owner: Owner) {
    for (const [id, session] of this.controllers) {
      if (session.owner === owner) this.controllers.delete(id);
    }
    owner.dispose();
  }

  release(owner: Owner) {
    this.attached.delete(owner);
    if (
      !queueOf(owner).hosted ||
      (!queueOf(owner).active &&
        !Array.from(this.controllers.entries()).some(
          ([id, session]) => session.owner === owner && this.restoring.has(id),
        ))
    ) {
      this.remove(owner);
      return;
    }
    if (owner instanceof CatalogActions) owner.detach();
    else owner.output.show(false);
  }

  private watch(target: Destination, owner: Owner, name: string) {
    if (!this.starting) return;
    const queue = queueOf(owner);
    const session = { target, owner, name, queue };
    const id = key(target);
    this.controllers.set(id, session);
    queue.observe({
      changed: () =>
        untrack(() => {
          if (queue.active) {
            this.active.set(id, session);
            if (target.type === "instance") library.catalogInstalls.add(target.id);
          } else if (this.active.get(id) === session) {
            this.active.delete(id);
            if (target.type === "instance") library.catalogInstalls.delete(target.id);
            if (!this.attached.has(owner)) {
              if (owner instanceof CatalogActions && owner.manual.length) {
                const profile = library.byId.get(target.id);
                if (profile) library.setDownloads(profile, owner.manual);
              }
              this.remove(owner);
            }
          }
          this.changed();
        }),
      flush: () => this.flush(),
      failed: (title, error) => {
        if (!this.attached.has(owner)) issue(title, describeError(error));
      },
    });
  }

  private changed() {
    void this.flush().catch(() => {
      if (this.saveFailed) return;
      this.saveFailed = true;
      issue(t("downloads.title"), t("catalog.saveFailed"));
    });
  }

  async flush() {
    if (!this.starting) return;
    await this.starting;
    const saved = Array.from(this.waiting.values());
    for (const { owner, target, queue } of this.active.values()) {
      const items = queue.snapshot();
      if (!items.length) continue;
      if (target.type === "instance" && owner instanceof CatalogActions)
        target.world = items.some((item) => item.kind === "dataPack") ? owner.destination : null;
      saved.push({ target, items });
    }
    await this.journal.update(saved);
    this.saveFailed = false;
  }
}

export const catalogs = new CatalogSessions();
