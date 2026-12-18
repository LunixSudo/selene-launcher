import { untrack } from "svelte";
import { api, type ContentKind, type Instance, type PackVersion } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { preferredRelease } from "#lib/loaders.ts";
import type { InstalledContent } from "./installed-content.svelte.ts";
import { isPreparing, prepare, replaceInstance, updatePack } from "./instances.svelte.ts";

const dismissed = $state<Record<string, boolean>>({});

export class InstanceUpdates {
  loaderTarget = $state<string | null>(null);
  packTarget = $state.raw<PackVersion | null>(null);
  counts = $state<Partial<Record<ContentKind, number>>>({});
  skipped = $state<Record<string, boolean>>({ pack: true });
  checking = $state(false);
  working = $state(false);
  checkFailed = $state(false);
  error = $state<string | null>(null);
  pending = $derived(
    (Object.keys(this.counts) as ContentKind[]).filter((kind) => this.counts[kind]),
  );
  changingPack = $derived(this.packTarget !== null && !this.skipped.pack);
  chosen = $derived(
    this.changingPack ||
      (this.loaderTarget !== null && !this.skipped.loader) ||
      this.pending.some((kind) => !this.skipped[kind]),
  );
  found = $derived(
    this.packTarget !== null || this.loaderTarget !== null || this.pending.length > 0,
  );
  #revision = 0;

  // Editing a name or cover replaces the instance but does not change the available builds.
  watch(instance: () => Instance, recheck: () => number, list: () => InstalledContent | null) {
    const key = $derived.by(() => {
      const { id, createdAt, version, loader, pack } = instance();
      return JSON.stringify([
        id,
        createdAt,
        version,
        loader?.loader,
        loader?.version,
        pack?.source,
        pack?.projectId,
        pack?.versionId,
        pack?.installing,
      ]);
    });
    $effect(() => {
      void key;
      const requested = recheck() > 0;
      untrack(() => {
        const selected = instance();
        if (requested) this.show(selected.id);
        void this.check(selected, requested ? null : list());
      });
      return () => {
        this.#revision++;
      };
    });
  }

  visible(id: string, requested: boolean) {
    return (
      !dismissed[id] &&
      !this.checking &&
      (this.found || this.checkFailed || this.error !== null || requested)
    );
  }

  dismiss(id: string) {
    dismissed[id] = true;
  }

  show(id: string) {
    delete dismissed[id];
  }

  async check(instance: Instance, list: InstalledContent | null = null) {
    const revision = ++this.#revision;
    const { id, version, pack, loader } = instance;
    this.loaderTarget = null;
    this.packTarget = null;
    this.counts = {};
    this.skipped = { pack: true };
    this.working = false;
    this.error = null;
    this.checkFailed = false;
    this.checking = !pack?.installing;
    if (pack?.installing) return;

    const kinds: ContentKind[] = loader ? ["mod", "resourcePack", "shaderPack"] : ["resourcePack"];
    const [packs, builds, ...files] = await Promise.allSettled([
      pack ? api.modpackVersions(pack.source, pack.projectId) : [],
      loader ? api.loaderVersions(loader.loader, version) : null,
      ...kinds.map(async (kind) => {
        const shared = list?.instanceId === id && list.kind === kind;
        const hashes = shared ? await list.initialHashes() : null;
        if (revision !== this.#revision) return null;
        if (!hashes && list?.previews?.instanceId === id) {
          const receive = list.previews.background(kind);
          return api.countContentUpdates(id, kind, null, (rows) => {
            if (revision === this.#revision) receive(rows);
          });
        }
        return api.countContentUpdates(id, kind, hashes);
      }),
    ] as const);
    if (revision !== this.#revision) return;
    if (packs.status === "fulfilled") {
      const newest = packs.value.find((item) => item.release) ?? packs.value[0];
      if (newest && newest.id !== pack?.versionId) this.packTarget = newest;
    }
    if (builds.status === "fulfilled" && builds.value && loader) {
      const preferred = preferredRelease(builds.value);
      const current = builds.value.findIndex((item) => item.version === loader.version);
      if (preferred && current > builds.value.indexOf(preferred))
        this.loaderTarget = preferred.version;
    }
    this.checkFailed = packs.status === "rejected" || builds.status === "rejected";
    for (const [index, result] of files.entries()) {
      if (result.status === "fulfilled" && result.value !== null) {
        this.counts[kinds[index]] = result.value;
      } else {
        this.checkFailed = true;
      }
    }
    this.checking = false;
  }

  async apply(instance: Instance, onupdated: () => void) {
    if (this.working || this.checking || !this.chosen || instance.pack?.installing) return;
    const revision = this.#revision;
    const { id } = instance;
    const target = this.skipped.loader ? null : this.loaderTarget;
    const kinds = this.pending.filter((kind) => !this.skipped[kind]);
    this.working = true;
    this.error = null;
    try {
      // A new pack can replace the loader and mods. Recheck it before offering those again.
      if (this.packTarget && this.changingPack) {
        const result = await updatePack(instance, this.packTarget.id);
        if (!result || revision !== this.#revision) return;
      } else {
        for (const kind of kinds) {
          await api.updateContent(id, kind, null);
          if (revision !== this.#revision) return;
        }
        if (target) {
          const downloading = isPreparing(id);
          const changed = await api.changeLoaderBuild(id, target);
          replaceInstance(changed);
          if (downloading) prepare(id);
          if (revision !== this.#revision) return;
        } else {
          void this.check(instance);
        }
      }
      onupdated();
    } catch (error) {
      if (revision === this.#revision) this.error = describeError(error);
    } finally {
      if (revision === this.#revision) this.working = false;
    }
  }
}
