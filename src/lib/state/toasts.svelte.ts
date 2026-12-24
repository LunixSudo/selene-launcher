export interface ToastMessage {
  kind: "success" | "info" | "error";
  title: string;
  body: string;
  action?: { label: string; run: () => void };
}

export type Toast = ToastMessage & { id: number };

const MAX_SHOWN = 3;

export const toasts = $state<Toast[]>([]);

let nextId = 0;

export function toast(message: ToastMessage) {
  toasts.push({ ...message, id: nextId++ });
  if (toasts.length > MAX_SHOWN) {
    toasts.shift();
  }
}

export function dismissToast(id: number) {
  const index = toasts.findIndex((entry) => entry.id === id);
  if (index >= 0) {
    toasts.splice(index, 1);
  }
}
