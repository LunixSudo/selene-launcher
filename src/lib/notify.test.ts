import { expect, test, vi } from "vitest";
import { withErrorToast } from "./notify.ts";
import { toast } from "./state/toasts.svelte.ts";

vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));
vi.mock("#lib/state/settings.svelte.ts", () => ({ settings: {} }));
vi.mock("#lib/state/toasts.svelte.ts", () => ({ toast: vi.fn() }));

test("menu actions stay quiet on success or cancellation and only show translated failures", async () => {
  await withErrorToast("Open", () => {});
  await withErrorToast("Copy", async () => {
    throw { kind: "cancelled", message: "private details" };
  });
  expect(toast).not.toHaveBeenCalled();

  await withErrorToast("Open", async () => {
    throw { kind: "io", message: "private path" };
  });
  expect(toast).toHaveBeenCalledExactlyOnceWith({
    title: "Open",
    kind: "error",
    body: "errors.io",
  });
});
