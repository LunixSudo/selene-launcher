import { expect, test } from "vitest";
import { describeError } from "#lib/errors.ts";
import { LANGUAGES, setLocale, t } from "./index.svelte.ts";
import { serverError } from "./local-servers.ts";

test("downloads and storage failures use the launcher messages in every language", async () => {
  for (const { value } of LANGUAGES) {
    await setLocale(value);
    for (const kind of [
      "downloadInterrupted",
      "fileMismatch",
      "serviceBusy",
      "network",
      "diskFull",
      "io",
    ] as const) {
      expect(serverError({ kind, message: "private details" })).toBe(t(`errors.${kind}`));
    }
  }
});

test("interrupted transfers show localized counts without exposing service details", async () => {
  const error = {
    kind: "downloadInterrupted",
    message: "private details",
    transfer: { received: 4096, total: 46_903_164 },
  };
  for (const { value } of LANGUAGES) {
    await setLocale(value);
    const message = serverError(error);
    expect(message).not.toContain("private");
    expect(message).not.toContain("{");
    expect(message).toMatch(/4[.,]1/);
    expect(message).toMatch(/46[.,]9/);
    expect(describeError(error)).toBe(message);
  }
  await setLocale("en");
  const nearlyComplete = serverError({ ...error, transfer: { received: 4999, total: 5000 } });
  expect(nearlyComplete).toContain("4,999");
  expect(nearlyComplete).toContain("5,000");
  for (const received of [-1, 0, "private", 5000, 5001, 4.5, Number.NaN]) {
    const malformed = { ...error, transfer: { received, total: 5000 } };
    expect(serverError(malformed)).toBe(t("errors.core"));
  }
});

test("server messages follow the error code across languages", async () => {
  const messages = new Set<string>();
  for (const { value } of LANGUAGES) {
    await setLocale(value);
    const message = serverError({
      kind: "core",
      serverCode: "portUnavailable",
      message: "private details",
    });
    expect(message).not.toContain("private");
    expect(message).not.toBe(t("errors.core"));
    expect(message).not.toContain("portUnavailable");
    messages.add(message);
  }
  expect(messages.size).toBe(LANGUAGES.length);
});

test("unrecognized errors do not display a path or a raw service response", () => {
  for (const error of [
    new Error("private details"),
    { kind: "unknown", message: "private details" },
    { kind: "constructor", message: "constructor" },
    { kind: "core", message: "private details", serverCode: "toString" },
    { kind: null, message: 42 },
    null,
  ]) {
    expect(serverError(error)).toBe(t("errors.core"));
    expect(describeError(error)).toBe(t("errors.core"));
  }
});
