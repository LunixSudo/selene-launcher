import { isCommandError } from "#lib/api.ts";
import { sizeFormatter } from "#lib/format.ts";
import { locale, t } from "#lib/i18n/index.svelte.ts";

export function describeError(error: unknown): string {
  if (!isCommandError(error)) return t("errors.core");
  if (error.kind === "downloadInterrupted" && error.transfer) {
    const { received, total } = error.transfer;
    const size = sizeFormatter();
    const format =
      size(received) === size(total)
        ? new Intl.NumberFormat(locale(), { style: "unit", unit: "byte" }).format
        : size;
    return t("downloads.interruptedAt", { received: format(received), total: format(total) });
  }
  return t(`errors.${error.kind}`);
}
