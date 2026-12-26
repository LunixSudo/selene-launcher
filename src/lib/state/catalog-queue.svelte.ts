import { SvelteMap } from "svelte/reactivity";
import {
  api,
  type CatalogItem,
  type ContentKind,
  type InstallPreview,
  type Source,
} from "#lib/api.ts";
import { type ApprovedFile, CatalogApproval } from "./catalog-approval.ts";
import { projectKey } from "./catalog-search.svelte.ts";

export interface PendingSelection extends CatalogItem {
  title: string;
  kind: ContentKind;
  approved: ApprovedFile[];
}

export interface QueueObserver {
  changed: () => void;
  flush: () => Promise<void>;
  failed: (title: string, error: unknown) => void;
}

interface InstallTarget {
  server?: boolean;
  drained?: () => void;
  writable: () => boolean;
  eligible: (project: CatalogItem, kind: ContentKind) => boolean;
  present?: (project: CatalogItem, kind: ContentKind, approved: ApprovedFile[]) => Promise<boolean>;
  reconnect?: () => Promise<void>;
  check: (project: CatalogItem, kind: ContentKind, queued: boolean) => Promise<InstallPreview>;
  write: (
    project: CatalogItem,
    kind: ContentKind,
    ticket: number,
    plan: InstallPreview,
  ) => Promise<boolean>;
  failed: (title: string, error: unknown) => void;
}

const MAX_CHECKS = 3;
const MAX_RETRIES = 2;
const MAX_TRANSFERS = 3;
const MAX_AHEAD = 6;

class Selection implements CatalogItem {
  readonly id: string;
  readonly source: Source;
  readonly title: string;
  stage = $state<"waiting" | "checking" | "planned" | "ready" | "writing" | "paused">("waiting");
  retries = 0;
  restored = false;
  approved: ApprovedFile[] = [];
  withdrawn = false;
  handle?: number;
  started = false;
  preparing = false;
  plan = $state.raw<InstallPreview>();

  constructor(
    { source, id, title }: CatalogItem & { title?: string },
    readonly kind: ContentKind,
  ) {
    this.id = id;
    this.source = source;
    this.title = title ?? id;
  }

  get project(): CatalogItem {
    return { source: this.source, id: this.id };
  }
}

/** Each target can inspect several clicks at once, but only the first entry can write. */
export class CatalogQueue {
  private readonly items = new SvelteMap<string, Selection>();
  private disposed = false;
  private observer?: QueueObserver;
  private retrying = false;
  preview = $state.raw<InstallPreview | null>(null);
  private readonly approval = new CatalogApproval();
  private checking = 0;
  private preparing = 0;
  private decision = $state.raw<Selection>();
  private readonly dependencies = $derived.by(() => {
    const reserved = new Map<string, Selection>();
    for (const selection of this.items.values()) {
      const plan = selection.plan;
      if (selection.withdrawn) continue;
      if (!plan) {
        for (const project of selection.approved) {
          const key = projectKey(project);
          if (key !== projectKey(selection) && !reserved.has(key)) reserved.set(key, selection);
        }
        continue;
      }
      for (const file of [...plan.mods, ...plan.manual]) {
        if (!file.project) continue;
        const key = projectKey(file.project);
        if (key !== projectKey(selection) && !reserved.has(key)) reserved.set(key, selection);
      }
    }
    return reserved;
  });

  constructor(private readonly target: InstallTarget) {}

  get active() {
    return this.items.size !== 0;
  }

  private get current() {
    return this.items.values().next().value;
  }

  get hosted() {
    return !!this.observer;
  }

  get title() {
    return this.current?.title;
  }

  get size() {
    return this.items.size;
  }

  get writing() {
    return this.current?.stage === "writing";
  }

  get paused() {
    return this.current?.stage === "paused";
  }

  // A decision further down the queue does not stop the head from downloading.
  get progressing() {
    return this.active && !this.paused && this.current !== this.decision;
  }

  get canCancel() {
    return this.size > 1 || (this.active && this.current?.stage !== "writing");
  }

  observe(observer: QueueObserver) {
    this.observer = observer;
  }

  snapshot(): PendingSelection[] {
    const selections = [];
    for (const { id, title, source, kind, approved, withdrawn } of this.items.values()) {
      if (!withdrawn) selections.push({ id, title, source, kind, approved });
    }
    return selections;
  }

  restore(items: PendingSelection[]) {
    if (this.disposed || this.active) return;
    for (const item of items) {
      const selection = new Selection(item, item.kind);
      selection.restored = true;
      selection.approved = item.approved;
      this.approval.remember(item.approved);
      this.items.set(projectKey(item), selection);
    }
    this.observer?.changed();
    // Only the ordered selections and exact approvals survive. Obtain fresh
    // tickets and recompute dependencies against the current files.
    for (let i = 0; i < MAX_CHECKS; i++) void this.checkNext();
  }

  async retry() {
    const current = this.current;
    if (!current || !this.paused || this.retrying) return;
    this.retrying = true;
    try {
      await this.target.reconnect?.();
    } finally {
      this.retrying = false;
    }
    if (this.current !== current || !this.paused || !this.target.writable()) return;
    for (const item of this.items.values()) {
      if (item.stage === "paused") {
        item.restored = true;
        item.stage = "waiting";
        item.retries = 0;
      }
    }
    for (let i = 0; i < MAX_CHECKS; i++) void this.checkNext();
  }

  cancelPending() {
    this.dismiss();
    for (const item of this.items.values()) {
      if (item.stage !== "writing") this.remove(item);
    }
    this.approval.clear();
    if (this.current?.plan) this.approval.accept(this.current.plan);
    this.observer?.changed();
  }

  dispose() {
    this.disposed = true;
    this.resetQueue();
  }

  // A different data pack destination invalidates only the old world's choices.
  // Keep the writer until its promise settles, so two writes can never overlap.
  withdraw(kind: ContentKind) {
    for (const selection of this.items.values()) {
      if (selection.kind !== kind) continue;
      if (selection === this.decision) this.dismiss();
      if (selection.stage === "writing") selection.withdrawn = true;
      else this.remove(selection);
    }
    this.approval.clear();
    for (const selection of this.items.values()) {
      if (
        !selection.withdrawn &&
        selection.plan &&
        (selection.stage === "ready" || selection.stage === "writing")
      )
        this.approval.accept(selection.plan);
    }
    void this.advance();
  }

  dependencyOf(project: CatalogItem) {
    return this.dependencies.get(projectKey(project))?.title;
  }

  status(project: CatalogItem) {
    const selection = this.items.get(projectKey(project));
    if (selection) {
      if (selection.stage === "writing") return "busy";
      if (selection.stage === "checking") return "checking";
      return "queued";
    }
    const key = projectKey(project);
    const owner = this.dependencies.get(key);
    if (owner) return owner.stage === "writing" ? "busy" : "queued";
    return undefined;
  }

  requestInstall(project: CatalogItem & { title?: string }, kind: ContentKind) {
    if (
      this.disposed ||
      this.preview ||
      !this.target.writable() ||
      this.status(project) ||
      !this.target.eligible(project, kind)
    )
      return;
    this.items.set(projectKey(project), new Selection(project, kind));
    this.observer?.changed();
    return this.checkNext();
  }

  private checkNext(): Promise<void> | undefined {
    if (this.disposed || this.paused || this.checking >= MAX_CHECKS) return;
    for (const selection of this.items.values()) {
      if (selection.stage === "waiting") return this.check(selection);
    }
    return undefined;
  }

  // Read ahead independently of the writer. A plan for a later selection is
  // advisory until all earlier changes have been reflected on disk.
  private async check(selection: Selection): Promise<void> {
    const { kind, project } = selection;
    selection.stage = "checking";
    this.checking++;
    const queued = this.current !== selection;
    const key = projectKey(project);
    try {
      const present =
        selection.restored && this.target.present
          ? await this.target.present(project, kind, selection.approved)
          : false;
      if ((present || !this.target.eligible(project, kind)) && this.items.get(key) === selection)
        this.remove(selection);
      if (this.items.get(key) === selection) {
        selection.restored = false;
        const plan = await this.target.check(project, kind, queued);
        if (this.items.get(key) === selection) {
          if (plan.prefetch !== undefined) selection.handle = plan.prefetch;
          if (!queued && plan.ticket === null) {
            this.stale(selection);
          } else {
            selection.plan = plan;
            selection.stage = "planned";
          }
        } else if (plan.prefetch !== undefined) {
          this.release(plan.prefetch);
        }
      }
    } catch (error) {
      if (this.items.get(key) === selection) this.fail(selection, error);
    } finally {
      this.checking--;
    }
    const progress = this.advance();
    void this.checkNext();
    return progress;
  }

  private fail(selection: Selection, error: unknown, storage = false) {
    this.target.failed(selection.title, error);
    this.observer?.failed(selection.title, error);
    const kind = (error as { kind?: string } | null)?.kind;
    if (
      this.observer &&
      !selection.withdrawn &&
      (storage || kind === "network" || kind === "downloadInterrupted" || kind === "serviceBusy")
    ) {
      selection.stage = "paused";
    } else {
      this.remove(selection);
    }
  }

  private stale(selection: Selection) {
    this.fail(selection, {
      kind: "serviceBusy",
      message: "Install plan no longer current",
    });
  }

  // Keep decisions in click order even when metadata arrives in reverse order.
  // An open prompt for a later selection must not pause an earlier transfer.
  private advance(): Promise<void> | undefined {
    if (this.disposed) return;
    // A failed post-install refresh can block new writes, but it must never
    // prevent the last completed entry from releasing the destination.
    if (this.active && !this.target.writable()) {
      if (this.observer && this.current) {
        if (this.current.stage !== "writing") {
          if (this.current === this.decision) this.dismiss();
          this.current.stage = "paused";
        }
        this.observer.changed();
        return;
      }
      this.resetQueue();
      return;
    }
    for (const selection of this.items.values()) {
      if (selection.stage === "writing") continue;
      if (!this.target.eligible(selection, selection.kind)) {
        if (selection === this.decision) this.dismiss();
        this.remove(selection);
        continue;
      }
      if (
        !selection.plan ||
        selection.stage === "checking" ||
        selection.stage === "paused" ||
        selection === this.decision
      )
        break;
      if (selection.stage === "ready") continue;
      const remaining = this.approval.remaining(selection.plan);
      if (remaining) {
        if (!this.decision) {
          this.decision = selection;
          this.preview = remaining;
        }
        break;
      }
      this.approve(selection, selection.plan);
    }

    this.observer?.changed();
    const first = this.current;
    if (!first) {
      this.approval.clear();
      return;
    }
    this.lookAhead(first);
    // Withdrawing a paused head may reveal an item that never got a check.
    if (first.stage === "waiting") return this.checkNext();
    if (first.stage !== "ready" || !first.plan) return;
    if (first.plan.ticket === null)
      return this.checking < MAX_CHECKS ? this.check(first) : undefined;
    if (first.preparing) return;
    return this.download(first, first.plan.ticket, first.plan);
  }

  private release(handle: number) {
    // Cleanup is idempotent and offers also expire in the native cache.
    void api.releaseCatalogPrefetch(!!this.target.server, handle).catch(() => {});
  }

  private remove(selection: Selection) {
    if (selection.handle !== undefined) this.release(selection.handle);
    this.items.delete(projectKey(selection));
    if (!this.disposed && !this.active) this.target.drained?.();
  }

  // Reserve one slot for the writer unless it is itself awaiting a transfer.
  // Read ahead only through consecutive, approved selections. A later selection
  // never needs to download a dependency already covered by an earlier one.
  private lookAhead(first: Selection) {
    const limit = MAX_TRANSFERS - (first.preparing ? 0 : 1);
    if (this.preparing >= limit) return;
    const reserved = new Set<string>();
    let ahead = 0;
    for (const selection of this.items.values()) {
      if (selection.stage !== "ready" && selection.stage !== "writing") break;
      if (selection !== first && ++ahead > MAX_AHEAD) break;
      const handle = selection.handle;
      if (selection !== first && handle !== undefined && !selection.started) {
        const skip = selection.approved.map((f) => f.sha1).filter((hash) => reserved.has(hash));
        void this.prepare(selection, handle, skip);
        if (this.preparing >= limit) break;
      }
      for (const file of selection.approved) reserved.add(file.sha1);
    }
  }

  private async prepare(selection: Selection, handle: number, skip: string[]) {
    this.preparing++;
    selection.started = true;
    selection.preparing = true;
    try {
      await this.observer?.flush();
      if (
        this.items.get(projectKey(selection)) !== selection ||
        this.paused ||
        !this.target.writable()
      )
        return;
      await api.prefetchCatalog(!!this.target.server, handle, skip);
    } catch {
      // Read-ahead is optional. The writer still requires a durable journal,
      // a fresh plan, and a verified download before making any change.
    } finally {
      this.preparing--;
      selection.preparing = false;
      void this.advance();
    }
  }

  private approve(selection: Selection, plan: InstallPreview) {
    selection.approved = this.approval.accept(plan);
    selection.stage = "ready";
  }

  private async download(
    selection: Selection,
    ticket: number,
    plan: InstallPreview,
  ): Promise<void> {
    selection.stage = "writing";
    let stale = false;
    let saving = !!this.observer;
    try {
      if (this.observer) {
        // Never start publishing files before the approved intent is durable.
        await this.observer.flush();
        if (this.current !== selection) return;
        if (selection.withdrawn || !this.target.writable()) {
          if (selection.withdrawn) this.remove(selection);
          else selection.stage = "paused";
          return this.advance();
        }
      }
      saving = false;
      stale = !(await this.target.write(selection.project, selection.kind, ticket, plan));
    } catch (error) {
      if (this.current === selection) this.fail(selection, error, saving);
      return this.advance();
    }
    if (this.current !== selection) return;
    if (stale && !selection.withdrawn && this.target.writable()) {
      // A slow decision can outlive the native ticket. Never loop on a changing target.
      if (selection.retries++ < MAX_RETRIES) {
        selection.plan = { ...plan, ticket: null };
        selection.stage = "ready";
        return this.advance();
      }
      this.stale(selection);
    } else {
      this.remove(selection);
    }
    return this.advance();
  }

  private dismiss() {
    this.decision = undefined;
    this.preview = null;
  }

  private resetQueue() {
    this.dismiss();
    for (const item of this.items.values()) this.remove(item);
    this.approval.clear();
  }

  install(preview = this.preview) {
    const selection = this.decision;
    if (!selection?.plan || preview !== this.preview) return;
    this.approve(selection, selection.plan);
    this.dismiss();
    return this.advance();
  }

  cancelInstall(preview = this.preview) {
    if (!this.decision || preview !== this.preview) return;
    this.remove(this.decision);
    this.dismiss();
    return this.advance();
  }
}
