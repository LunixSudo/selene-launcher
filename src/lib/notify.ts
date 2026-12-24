import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { isCommandError } from "#lib/api.ts";
import { describeError } from "#lib/errors.ts";
import { settings } from "#lib/state/settings.svelte.ts";
import { type ToastMessage, toast } from "#lib/state/toasts.svelte.ts";

export async function withErrorToast(title: string, action: () => unknown) {
  try {
    await action();
  } catch (error) {
    if (isCommandError(error) && error.kind === "cancelled") return;
    toast({ kind: "error", title, body: describeError(error) });
  }
}

export async function notify(message: ToastMessage) {
  if (document.hasFocus()) {
    toast(message);
    return;
  }
  if (!settings.notifications) {
    return;
  }
  try {
    const allowed = (await isPermissionGranted()) || (await requestPermission()) === "granted";
    if (allowed) {
      sendNotification({ title: message.title, body: message.body });
    }
  } catch {
    // Windows may block notifications.
  }
}
