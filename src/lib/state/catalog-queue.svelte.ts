import { SvelteMap } from "svelte/reactivity";
import type { CatalogItem, ContentKind, InstallPreview, Source } from "#lib/api.ts";
import { CatalogApproval } from "./catalog-approval.ts";
import { projectKey } from "./catalog-search.svelte.ts";

interface InstallTarget {
  writable: () => boolean;
  eligible: (project: CatalogItem, kind: ContentKind) => boolean;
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

class Selection implements CatalogItem {
  readonly id: string;
  readonly source: Source;
  readonly title: string;
  stage = $state<"waiting" | "checking" | "planned" | "ready" | "writing">("waiting");
  retries = 0;
  withdrawn = false;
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
  preview = $state.raw<InstallPreview | null>(null);
  private readonly approval = new CatalogApproval();
  private checking = 0;
  private decision?: Selection;
  private readonly dependencies = $derived.by(() => {
    const reserved = new Map<string, Selection>();
    for (const selection of this.items.values()) {
      const plan = selection.plan;
      if (!plan || selection.withdrawn) continue;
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

  dispose() {
    this.disposed = true;
    this.resetQueue();
  }

  // A different data pack destination invalidates only the old world's choices.
  // Keep the writer until its promise settles, so two writes can never overlap.
  withdraw(kind: ContentKind) {
    for (const [key, selection] of this.items) {
      if (selection.kind !== kind) continue;
      if (selection === this.decision) this.dismiss();
      if (selection.stage === "writing") selection.withdrawn = true;
      else this.items.delete(key);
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
    return this.checkNext();
  }

  private checkNext(): Promise<void> | undefined {
    if (this.disposed || this.checking >= MAX_CHECKS) return;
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
      const plan = await this.target.check(project, kind, queued);
      if (this.items.get(key) === selection) {
        if (!queued && plan.ticket === null) {
          this.stale(selection);
        } else {
          selection.plan = plan;
          selection.stage = "planned";
        }
      }
    } catch (error) {
      if (this.items.get(key) === selection) {
        this.target.failed(selection.title, error);
        this.items.delete(key);
      }
    } finally {
      this.checking--;
    }
    const progress = this.advance();
    void this.checkNext();
    return progress;
  }

  private stale(selection: Selection) {
    this.target.failed(selection.title, {
      kind: "serviceBusy",
      message: "Install plan no longer current",
    });
    this.items.delete(projectKey(selection));
  }

  // Keep decisions in click order even when metadata arrives in reverse order.
  // An open prompt for a later selection must not pause an earlier transfer.
  private advance(): Promise<void> | undefined {
    if (this.disposed || !this.target.writable()) {
      this.resetQueue();
      return;
    }
    for (const selection of this.items.values()) {
      if (selection.stage === "writing") continue;
      if (!this.target.eligible(selection, selection.kind)) {
        if (selection === this.decision) this.dismiss();
        this.items.delete(projectKey(selection));
        continue;
      }
      if (!selection.plan || selection.stage === "checking" || selection === this.decision) break;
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

    const first = this.current;
    if (!first) {
      this.approval.clear();
      return;
    }
    if (first.stage !== "ready" || !first.plan) return;
    if (first.plan.ticket === null)
      return this.checking < MAX_CHECKS ? this.check(first) : undefined;
    return this.download(first, first.plan.ticket, first.plan);
  }

  private approve(selection: Selection, plan: InstallPreview) {
    this.approval.accept(plan);
    selection.stage = "ready";
  }

  private async download(
    selection: Selection,
    ticket: number,
    plan: InstallPreview,
  ): Promise<void> {
    selection.stage = "writing";
    let stale = false;
    try {
      stale = !(await this.target.write(selection.project, selection.kind, ticket, plan));
    } catch (error) {
      if (this.current === selection) this.target.failed(selection.title, error);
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
      this.items.delete(projectKey(selection));
    }
    return this.advance();
  }

  private dismiss() {
    this.decision = undefined;
    this.preview = null;
  }

  private resetQueue() {
    this.dismiss();
    this.items.clear();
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
    this.items.delete(projectKey(this.decision));
    this.dismiss();
    return this.advance();
  }
}
