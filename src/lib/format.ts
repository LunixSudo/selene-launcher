import { createSubscriber } from "svelte/reactivity";
import { type Locale, locale, t } from "#lib/i18n/index.svelte.ts";

export function sizeFormatter() {
  const language = locale();
  const formatter = (unit: string) =>
    new Intl.NumberFormat(language, { style: "unit", unit, maximumFractionDigits: 1 });
  const units = [
    formatter("byte"),
    formatter("kilobyte"),
    formatter("megabyte"),
    formatter("gigabyte"),
  ] as const;
  return (bytes: number) => {
    const index = bytes < 1000 ? 0 : bytes < 1_000_000 ? 1 : bytes < 1_000_000_000 ? 2 : 3;
    return units[index].format(bytes / 1000 ** index);
  };
}

export function playTime(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) {
    return t("instances.minutes", { minutes: Math.max(1, minutes) });
  }
  const hours = Math.floor(minutes / 60);
  return minutes % 60 === 0
    ? t("instances.wholeHours", { hours })
    : t("instances.hours", { hours, minutes: minutes % 60 });
}

const relativeFormats = new Map<Locale, Intl.RelativeTimeFormat>();
const minute = 60_000;

const subscribeToClock = createSubscriber((update) => {
  let timer: ReturnType<typeof setInterval> | undefined;
  function resume() {
    clearInterval(timer);
    if (!document.hidden) timer = setInterval(update, minute);
  }
  function visibilityChanged() {
    resume();
    if (!document.hidden) update();
  }
  resume();
  document.addEventListener("visibilitychange", visibilityChanged);
  return () => {
    clearInterval(timer);
    document.removeEventListener("visibilitychange", visibilityChanged);
  };
});

function calendarDay(date: Date) {
  return Date.UTC(date.getFullYear(), date.getMonth(), date.getDate()) / 86_400_000;
}

export function relativeTime(date: string): string {
  const timestamp = Date.parse(date);
  if (!Number.isFinite(timestamp)) return "—";
  subscribeToClock();
  const language = locale();
  let format = relativeFormats.get(language);
  if (!format) {
    format = new Intl.RelativeTimeFormat(language, { numeric: "auto" });
    relativeFormats.set(language, format);
  }
  const now = Date.now();
  const minutes = Math.trunc((timestamp - now) / minute);
  if (Math.abs(minutes) < 60) return format.format(minutes, "minute");
  const hours = Math.trunc(minutes / 60);
  if (Math.abs(hours) < 24) return format.format(hours, "hour");
  const days = calendarDay(new Date(timestamp)) - calendarDay(new Date(now));
  return format.format(days, "day");
}
