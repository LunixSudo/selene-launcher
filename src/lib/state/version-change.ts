import { api, type ContentKind, type Instance, isCommandError } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { notify } from "#lib/notify.ts";
import { library, patchInstance, prepare } from "./instances.svelte.ts";

interface VersionExtras {
  updatePacks: boolean;
  updateShaders: boolean;
  download: boolean;
}

export async function finishVersionChange(changed: Instance, options: VersionExtras) {
  const { id, createdAt, version, loader } = changed;
  if (!patchInstance(changed, { version, loader })) return;
  if (library.launches.get(id)?.status === "failed") library.launches.delete(id);

  const current = () => {
    const item = library.byId.get(id);
    return (
      item?.createdAt === createdAt &&
      item.version === version &&
      item.loader?.loader === loader?.loader &&
      item.loader?.version === loader?.version
    );
  };

  const kinds: ContentKind[] = [];
  if (options.updatePacks) kinds.push("resourcePack");
  if (options.updateShaders && loader) kinds.push("shaderPack");

  // Both changes need the same instance lock. Keep Play busy between progress events.
  if (kinds.length) {
    const failures = new Map<string, string[]>();
    library.updatingPacks.set(id, changed);
    try {
      for (const kind of kinds) {
        try {
          await api.updateContent(id, kind, null);
        } catch (error) {
          if (isCommandError(error) && error.kind === "cancelled") return;
          const reason = describeError(error);
          const label = t(`content.kinds.${kind}`);
          failures.set(reason, [...(failures.get(reason) ?? []), label]);
        }
        if (!current()) return;
      }
    } finally {
      if (library.updatingPacks.get(id) === changed) library.updatingPacks.delete(id);
    }
    if (failures.size) {
      const body = Array.from(failures, ([reason, labels]) => `${labels.join(", ")} — ${reason}`);
      void notify({
        kind: "error",
        title: t("changeVersion.incomplete", { name: changed.name }),
        body: body.join(" "),
      });
    }
  }
  if (options.download) prepare(id);
}
