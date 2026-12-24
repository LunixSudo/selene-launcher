import { en } from "./en";
import { ru } from "./ru";

export type Messages = typeof ru;
export type Locale = "ru" | "en" | "uk" | "de" | "es" | "pt-BR" | "pl" | "tr" | "zh-CN";

/** Each language under its own name, the way the language list shows it. */
export const LANGUAGES: { value: Locale; label: string }[] = [
  { value: "ru", label: "Русский" },
  { value: "en", label: "English" },
  { value: "uk", label: "Українська" },
  { value: "de", label: "Deutsch" },
  { value: "es", label: "Español" },
  { value: "pt-BR", label: "Português (Brasil)" },
  { value: "pl", label: "Polski" },
  { value: "tr", label: "Türkçe" },
  { value: "zh-CN", label: "简体中文" },
];

/** Languages the team writes itself; the others are machine translations. */
export const CHECKED_LOCALES: Locale[] = ["ru", "en"];

type Leaves<T, Prefix extends string = ""> = {
  [K in keyof T & string]: T[K] extends string ? `${Prefix}${K}` : Leaves<T[K], `${Prefix}${K}.`>;
}[keyof T & string];

export type MessageKey = Leaves<Messages>;

const STORAGE_KEY = "locale";
const catalogs = {
  ru: () => ru,
  en: () => en,
  uk: async () => (await import("./uk")).uk,
  de: async () => (await import("./de")).de,
  es: async () => (await import("./es")).es,
  "pt-BR": async () => (await import("./pt-BR")).ptBR,
  pl: async () => (await import("./pl")).pl,
  tr: async () => (await import("./tr")).tr,
  "zh-CN": async () => (await import("./zh-CN")).zhCN,
} satisfies Record<Locale, () => Messages | Promise<Messages>>;

async function readLocale(locale: Locale) {
  return { locale, messages: await catalogs[locale]() };
}

const initial = await readLocale(initialLocale()).catch(() => readLocale("en"));
let current = $state.raw(initial);
let latestChoice = 0;

function initialLocale(): Locale {
  try {
    const saved = globalThis.window?.localStorage.getItem(STORAGE_KEY);
    const choice = LANGUAGES.find((option) => option.value === saved);
    if (choice) return choice.value;
  } catch {
    // Storage can be unavailable; fall back to the system language.
  }
  for (const wanted of globalThis.navigator?.languages ?? []) {
    const match = matchLocale(wanted);
    if (match) {
      return match;
    }
  }
  return "en";
}

/** `pt-PT` still gets Brazilian Portuguese and `zh-TW` simplified Chinese: close beats English. */
function matchLocale(tag: string): Locale | null {
  const normalized = tag.toLowerCase();
  const exact = LANGUAGES.find(({ value }) => value.toLowerCase() === normalized);
  if (exact) return exact.value;
  const [language] = normalized.split("-");
  return (
    LANGUAGES.find(({ value }) => value.toLowerCase().split("-")[0] === language)?.value ?? null
  );
}

export function locale(): Locale {
  return current.locale;
}

export async function setLocale(next: Locale) {
  const choice = ++latestChoice;
  try {
    const selected = await readLocale(next);
    if (choice !== latestChoice) return;
    current = selected;
  } catch (error) {
    if (choice !== latestChoice) return;
    throw error;
  }

  try {
    globalThis.window?.localStorage.setItem(STORAGE_KEY, next);
  } catch {
    // Not remembering the choice is fine.
  }
}

export function t(key: MessageKey, params?: Record<string, string | number>): string {
  let node: unknown = current.messages;
  for (const part of key.split(".")) {
    if (typeof node !== "object" || !node || !Object.hasOwn(node, part)) return key;
    node = (node as Record<string, unknown>)[part];
  }
  if (typeof node !== "string") return key;
  if (!params) return node;
  return node.replace(/\{(\w+)\}/g, (match, name: string) =>
    Object.hasOwn(params, name) ? String(params[name]) : match,
  );
}
