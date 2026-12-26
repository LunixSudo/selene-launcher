import type {
  CatalogItem,
  ContentKind,
  InstallPreview,
  ManualDownload,
  PlannedFile,
} from "#lib/api.ts";

export interface ApprovedFile extends CatalogItem {
  kind: ContentKind;
  sha1: string;
}

export function approvedFile({ project, kind, sha1 }: PlannedFile): ApprovedFile {
  return { source: project.source, id: project.id, kind, sha1 };
}

// A project can publish another build while the queue is running. An approval
// covers this file in this catalog, never another download with a similar name.
function fileKey(file: ApprovedFile) {
  return JSON.stringify([file.source, file.id, file.kind, file.sha1]);
}

function manualKey(file: ManualDownload) {
  return JSON.stringify([file.project?.source, file.project?.id, file.url, file.folder]);
}

export class CatalogApproval {
  private readonly files = new Set<string>();

  remaining(plan: InstallPreview): InstallPreview | null {
    const mods = plan.mods.filter(
      (file) => file.requested || !this.files.has(fileKey(approvedFile(file))),
    );
    const manual = plan.manual.filter((file) => !this.files.has(manualKey(file)));
    if (!manual.length && !mods.some((file) => !file.requested)) return null;
    return { ...plan, mods, manual };
  }

  remember(approved: ApprovedFile[]) {
    for (const file of approved) this.files.add(fileKey(file));
  }

  accept(plan: InstallPreview) {
    const approved = plan.mods.map(approvedFile);
    this.remember(approved);
    for (const file of plan.manual) this.files.add(manualKey(file));
    return approved;
  }

  clear() {
    this.files.clear();
  }
}
