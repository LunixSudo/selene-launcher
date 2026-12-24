import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { relativeTime } from "./format.ts";

vi.mock("#lib/i18n/index.svelte.ts", () => ({ locale: () => "en" }));

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date(2026, 2, 20, 10, 0));
});

afterEach(() => vi.useRealTimers());

test("an invalid imported date leaves the rest of the library readable", () => {
  expect(relativeTime("unknown")).toBe("—");
});

test("elapsed time counts complete minutes and hours", () => {
  const before = (seconds: number) => new Date(Date.now() - seconds * 1000).toISOString();
  expect(relativeTime(before(59))).toBe("this minute");
  expect(relativeTime(before(60))).toBe("1 minute ago");
  expect(relativeTime(before(3599))).toBe("59 minutes ago");
  expect(relativeTime(before(3600))).toBe("1 hour ago");
  expect(relativeTime(before(86399))).toBe("23 hours ago");
});

test("relative days follow the local calendar", () => {
  expect(relativeTime(new Date(2026, 2, 19, 9).toISOString())).toBe("yesterday");
  expect(relativeTime(new Date(2026, 2, 18, 23).toISOString())).toBe("2 days ago");
});
