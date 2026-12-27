import { untrack } from "svelte";
import { api, type ContentKind, type Instance, type PackVersion } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { preferredRelease } from "#lib/loaders.ts";
import type { InstalledContent } from "./installed-content.svelte.ts";
import { isPreparing, library, patchInstance, prepare, updatePack } from "./instances.svelte.ts";

const dismissed = $state<Record<string, boolean>>({});

// Renaming an instance or changing its cover keeps the builds and update choices intact.
function updateKey({ id, createdAt, version, loader, pack }: Instance) {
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
}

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
  #checkedKey?: string;

  watch(
    instance: () => Instance | null,
    recheck: () => number,
    list: () => InstalledContent | null,
  ) {
    const key = $derived.by(() => {
      const current = instance();
      return current && updateKey(current);
    });
    $effect(() => {
      if (!key) {
        this.checking = false;
        return;
      }
      const requested = recheck() > 0;
      untrack(() => {
        const selected = instance();
        if (!selected) return;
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
    const key = updateKey(instance);
    const same = this.#checkedKey === key;
    const selectedPack = same && this.changingPack ? this.packTarget?.id : null;
    this.#checkedKey = key;
    this.loaderTarget = null;
    this.packTarget = null;
    this.counts = {};
    this.skipped = same ? { ...this.skipped, pack: true } : { pack: true };
    this.working = false;
    this.error = null;
    this.checkFailed = false;
    this.checking = !pack?.installing;
    if (pack?.installing) return;

    const kinds: ContentKind[] = loader ? ["mod", "resourcePack", "shaderPack"] : ["resourcePack"];
    const [packs, builds, ...files] = await Promise.allSettled([
      pack ? api.modpackVersions(pack.source, pack.projectId) : [],
      loader ? api.loaderVersions(loader.loader, version, true) : null,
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
      if (newest && newest.id !== pack?.versionId) {
        this.packTarget = newest;
        this.skipped.pack = newest.id !== selectedPack;
      }
    }
    if (builds.status === "fulfilled" && builds.value && loader) {
      const preferred = preferredRelease(builds.value);
      const current = builds.value.findIndex((item) => item.version === loader.version);
      if (preferred && current > builds.value.indexOf(preferred))
        this.loaderTarget = preferred.version;
    }
    this.checkFailed = packs.status === "rejected" || builds.status === "rejected";
    for (const [index, kind] of kinds.entries()) {
      const result = files[index];
      if (result?.status === "fulfilled" && result.value !== null) {
        this.counts[kind] = result.value;
      } else {
        this.checkFailed = true;
      }
    }
    this.checking = false;
  }

  async apply(instance: Instance, onupdated: () => void) {
    if (this.working || this.checking || !this.chosen || instance.pack?.installing) return;
    const key = updateKey(instance);
    if (key !== this.#checkedKey) return;
    const revision = this.#revision;
    const { id } = instance;
    const target = this.skipped.loader ? null : this.loaderTarget;
    const kinds = this.pending.filter((kind) => !this.skipped[kind]);
    let updated = false;
    this.working = true;
    this.error = null;
    try {
      // A pack update can replace the loader and mods. Recheck the pack before offering either.
      if (this.packTarget && this.changingPack) {
        const result = await updatePack(instance, this.packTarget.id);
        if (!result || revision !== this.#revision) return;
      } else {
        for (const kind of kinds) {
          await api.updateContent(id, kind, null);
          if (revision !== this.#revision) return;
          delete this.counts[kind];
          updated = true;
        }
        if (target) {
          const downloading = isPreparing(id);
          const changed = await api.changeLoaderBuild(instance, target);
          const current = library.instances.find((item) => item.id === id);
          if (!current || updateKey(current) !== key) return;
          if (!patchInstance(instance, { loader: changed.loader })) return;
          if (downloading) prepare(id);
          if (revision !== this.#revision) return;
        } else {
          void this.check(instance);
        }
      }
    } catch (error) {
      if (revision !== this.#revision) return;
      this.error = describeError(error);
      if (!updated) return;
    } finally {
      if (revision === this.#revision) this.working = false;
    }
    onupdated();
  }
}
