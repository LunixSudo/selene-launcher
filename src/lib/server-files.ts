import { invoke } from "@tauri-apps/api/core";
import { t } from "#lib/i18n/index.svelte.ts";
import { serverError } from "#lib/i18n/local-servers.ts";

export interface Entry {
  name: string;
  directory: boolean;
  editable: boolean;
}

export function editorUrl(id: string, file?: string) {
  const params = new URLSearchParams({ server: id });
  if (file) params.set("file", file);
  return `/server-editor?${params}`;
}

export function parentFolder(path: string) {
  const slash = path.lastIndexOf("/");
  return slash < 0 ? "" : path.slice(0, slash);
}

export function childPath(folder: string, name: string) {
  return folder ? `${folder}/${name}` : name;
}

export function readServerText(id: string, path: string) {
  return invoke<string>("server_read_text", { id, path });
}

export function validateNewServerFile(id: string, path: string) {
  return invoke<void>("server_validate_new_file", { id, path });
}

export function writeServerText(id: string, path: string, original: string | null, text: string) {
  return invoke<void>("server_write_text", { id, path, original, text });
}

export function serverFileError(err: unknown) {
  const message =
    typeof err === "object" && err !== null && "message" in err ? String(err.message) : String(err);
  const code = message.replace(/^local server: /, "");
  switch (code) {
    case "io":
      return t("errors.io");
    case "readOnly":
    case "editConflict":
    case "fileTooLarge":
    case "invalidPath":
    case "incompatibleArchive":
    case "noWorlds":
      return t(`workbench.${code}`);
    default:
      return serverError(err);
  }
}
