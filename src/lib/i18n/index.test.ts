import { afterEach, expect, test, vi } from "vitest";

afterEach(() => {
  vi.doUnmock("./de");
  vi.unstubAllGlobals();
  vi.resetModules();
});

test("the selected language takes precedence over system preferences", async () => {
  vi.stubGlobal("window", { localStorage: { getItem: () => "uk" } });
  vi.stubGlobal("navigator", { languages: ["en-US"] });
  const { locale } = await import("./index.svelte.ts");
  expect(locale()).toBe("uk");
});

test("an obsolete stored locale falls back to the first supported system language", async () => {
  vi.stubGlobal("window", { localStorage: { getItem: () => "constructor" } });
  vi.stubGlobal("navigator", { languages: ["it-IT", "ru-RU"] });
  const { locale, t } = await import("./index.svelte.ts");
  expect(locale()).toBe("ru");
  expect(typeof t("settings.game")).toBe("string");
  const { categoryName } = await import("../categories.ts");
  expect(categoryName("constructor")).toBe("Constructor");
  expect(categoryName("adventure")).toBe("Приключения");
});

test("regional fallbacks work without access to storage", async () => {
  vi.stubGlobal("window", {
    get localStorage() {
      throw new Error("storage unavailable");
    },
  });
  vi.stubGlobal("navigator", { languages: ["pt-PT"] });
  const { locale } = await import("./index.svelte.ts");
  expect(locale()).toBe("pt-BR");
});

test("launching in Russian does not import unselected languages", async () => {
  const request = vi.fn(() => ({ de: {} }));
  vi.doMock("./de", request);
  vi.stubGlobal("navigator", { languages: ["ru"] });
  const { locale, t } = await import("./index.svelte.ts");
  expect(locale()).toBe("ru");
  expect(t("settings.language")).toBe("Язык");
  expect(request).not.toHaveBeenCalled();
});

test("only the last selection changes the interface and stored preference", async () => {
  const setItem = vi.fn();
  vi.stubGlobal("window", { localStorage: { getItem: () => "en", setItem } });
  const { locale, setLocale, t } = await import("./index.svelte.ts");
  await Promise.all([setLocale("de"), setLocale("ru")]);
  expect(locale()).toBe("ru");
  expect(t("settings.language")).toBe("Язык");
  expect(setItem.mock.calls).toEqual([["locale", "ru"]]);
});

test("a missing language file at startup leaves the preference intact", async () => {
  const setItem = vi.fn();
  vi.doMock("./de", () => {
    throw new Error("unavailable");
  });
  vi.stubGlobal("window", { localStorage: { getItem: () => "de", setItem } });
  const { locale, t } = await import("./index.svelte.ts");
  expect(locale()).toBe("en");
  expect(t("settings.language")).toBe("Language");
  expect(setItem).not.toHaveBeenCalled();
});

test("a failed switch keeps the current language and can be superseded", async () => {
  const setItem = vi.fn();
  vi.doMock("./de", () => {
    throw new Error("unavailable");
  });
  vi.stubGlobal("window", { localStorage: { getItem: () => "uk", setItem } });
  const { locale, setLocale, t } = await import("./index.svelte.ts");
  await expect(setLocale("de")).rejects.toThrow();
  expect(locale()).toBe("uk");
  expect(t("settings.language")).toBe("Мова");
  expect(setItem).not.toHaveBeenCalled();
  await Promise.all([setLocale("de"), setLocale("es")]);
  expect(locale()).toBe("es");
  expect(setItem.mock.calls).toEqual([["locale", "es"]]);
});
