import type { InstalledFile } from "#lib/api.ts";
import { PREVIEW_ROWS } from "./installed-content.svelte.ts";

export const ROW_STEP = 58; // 56px row and its 2px gap
const GROUP_SIZE = 8;
export const PREFETCH_DISTANCE = ROW_STEP * 4;

export function filterContent(files: InstalledFile[], query: string) {
  const text = query.trim().toLowerCase();
  if (!text) return files;
  return files.filter(
    (file) =>
      file.title?.toLowerCase().includes(text) || file.fileName.toLowerCase().includes(text),
  );
}

export function contentGroups(files: InstalledFile[], viewportHeight = Infinity) {
  // The full window height also leaves room for scrolling past the first screen.
  const first = Math.min(PREVIEW_ROWS, Math.max(GROUP_SIZE, Math.ceil(viewportHeight / ROW_STEP)));
  const groups: InstalledFile[][] = [];
  for (let i = 0; i < files.length; ) {
    const end = i === 0 ? first : i + GROUP_SIZE;
    groups.push(files.slice(i, end));
    i = end;
  }
  return groups;
}

export function hasWarning(file: InstalledFile) {
  return file.issues.length > 0 || (!file.enabled && file.fitsVersion === false);
}

export function groupNames(group: InstalledFile[], checking: boolean) {
  return group
    .map((file) => file.title?.trim().replace(/[\r\n]/g, " ") || (checking ? "" : file.fileName))
    .join("\n");
}
