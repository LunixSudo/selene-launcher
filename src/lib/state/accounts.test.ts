import { beforeEach, expect, test, vi } from "vitest";
import { type AccountList, api } from "#lib/api.ts";
import { prepareAll } from "./instances.svelte.ts";
import { clearSkinProfile } from "./skin-profile.svelte.ts";

vi.mock("#lib/api.ts", () => ({
  api: {
    accounts: vi.fn(),
    signIn: vi.fn(),
    signOut: vi.fn(),
    setActiveAccount: vi.fn(),
  },
  isCommandError: (error: unknown) => !!error && typeof error === "object" && "kind" in error,
}));
vi.mock("#lib/i18n/index.svelte.ts", () => ({ t: (key: string) => key }));
vi.mock("./instances.svelte.ts", () => ({ prepareAll: vi.fn() }));
vi.mock("./skin-profile.svelte.ts", () => ({ clearSkinProfile: vi.fn() }));

const first = { id: "one", name: "One", skin: null };
const second = { id: "two", name: "Two", skin: null };
const saved = { accounts: [first, second], active: first.id };

beforeEach(() => {
  vi.resetModules();
  vi.resetAllMocks();
});

test("a failed account read can be retried without opening Microsoft sign-in", async () => {
  const { loadAccounts, session, activeAccount } = await import("./accounts.svelte.ts");
  vi.mocked(api.accounts).mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce(saved);
  await loadAccounts();
  expect(session.loadFailed).toBe(true);
  expect(session.loading).toBe(false);
  await loadAccounts();
  expect(activeAccount()).toEqual(first);
  expect(session.loadFailed).toBe(false);
  expect(api.signIn).not.toHaveBeenCalled();
});

test("a delayed profile refresh cannot undo an account switch", async () => {
  const { loadAccounts, switchAccount, activeAccount, session } = await import(
    "./accounts.svelte.ts"
  );
  const pending = Promise.withResolvers<AccountList>();
  vi.mocked(api.accounts).mockResolvedValueOnce(saved).mockReturnValueOnce(pending.promise);
  await loadAccounts();
  const reading = loadAccounts();
  await switchAccount(second.id);
  pending.resolve(saved);
  await reading;
  expect(activeAccount()).toEqual(second);
  expect(session.loading).toBe(false);
  expect(clearSkinProfile).toHaveBeenCalledTimes(1);
});

test("sign-in replaces an older failed read and starts preparation once", async () => {
  const { loadAccounts, signIn, activeAccount, session } = await import("./accounts.svelte.ts");
  const pending = Promise.withResolvers<AccountList>();
  vi.mocked(api.accounts).mockReturnValueOnce(pending.promise).mockResolvedValueOnce(saved);
  vi.mocked(api.signIn).mockResolvedValueOnce(first);
  const reading = loadAccounts();
  const signingIn = signIn();
  expect(await signIn()).toBe(false);
  expect(await signingIn).toBe(true);
  pending.reject(new Error("stale"));
  await reading;
  expect(activeAccount()).toEqual(first);
  expect(session.loadFailed).toBe(false);
  expect(session.error).toBeNull();
  expect(api.signIn).toHaveBeenCalledTimes(1);
  expect(prepareAll).toHaveBeenCalledTimes(1);
});

test("a failed switch keeps the active profile and releases the controls", async () => {
  const { activeAccount, loadAccounts, switchAccount, session } = await import(
    "./accounts.svelte.ts"
  );
  vi.mocked(api.accounts).mockResolvedValueOnce(saved);
  await loadAccounts();
  const switching = Promise.withResolvers<void>();
  vi.mocked(api.setActiveAccount).mockReturnValueOnce(switching.promise);
  const pending = switchAccount(second.id);
  await switchAccount(first.id);
  switching.reject(new Error("failed"));
  await pending;
  expect(api.setActiveAccount).toHaveBeenCalledTimes(1);
  expect(activeAccount()).toEqual(first);
  expect(clearSkinProfile).not.toHaveBeenCalled();
  expect(session.changing).toBe(false);
});

test("signing out cannot leave the removed profile active when the reload fails", async () => {
  const { activeAccount, signOut, loadAccounts, session } = await import("./accounts.svelte.ts");
  vi.mocked(api.accounts).mockResolvedValueOnce(saved).mockRejectedValueOnce(new Error("offline"));
  await loadAccounts();
  await signOut(first.id);
  expect(activeAccount()).toBeUndefined();
  expect(session.loadFailed).toBe(true);
  expect(session.accounts).toEqual([second]);
  expect(clearSkinProfile).toHaveBeenCalledTimes(1);
});
