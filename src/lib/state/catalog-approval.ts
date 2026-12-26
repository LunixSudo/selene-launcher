import type { InstallPreview, ManualDownload, PlannedFile } from "#lib/api.ts";

// A project can publish another build while the queue is running. An approval
// covers this file in this catalog, never another download with a similar name.
function fileKey(file: PlannedFile) {
  return JSON.stringify([file.project.source, file.project.id, file.kind, file.sha1]);
}

function manualKey(file: ManualDownload) {
  return JSON.stringify([file.project?.source, file.project?.id, file.url, file.folder]);
}

export class CatalogApproval {
  private readonly files = new Set<string>();

  remaining(plan: InstallPreview): InstallPreview | null {
    const mods = plan.mods.filter((file) => file.requested || !this.files.has(fileKey(file)));
    const manual = plan.manual.filter((file) => !this.files.has(manualKey(file)));
    if (!manual.length && !mods.some((file) => !file.requested)) return null;
    return { ...plan, mods, manual };
  }

  accept(plan: InstallPreview) {
    for (const file of plan.mods) this.files.add(fileKey(file));
    for (const file of plan.manual) this.files.add(manualKey(file));
  }

  clear() {
    this.files.clear();
  }
}
