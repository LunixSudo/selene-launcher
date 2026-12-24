import { beforeEach, expect, test, vi } from "vitest";
import { type AccountList, api } from "#lib/api.ts";
import { prepareAll } from "./instances.svelte.ts";
import { clearSkinProfile } from "./skin-profile.svelte.ts";

vi.mock("#lib/api.ts", () => ({
  api: {
    accounts: vi.fn(),
    signIn: vi.fn(),
    cancelSignIn: vi.fn(),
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

test("repeated cancellation sends one command and a cancelled sign-in stays quiet", async () => {
  const { cancelSignIn, signIn, session } = await import("./accounts.svelte.ts");
  const pending = Promise.withResolvers<never>();
  const stopping = Promise.withResolvers<void>();
  vi.mocked(api.signIn).mockReturnValueOnce(pending.promise);
  vi.mocked(api.cancelSignIn).mockReturnValue(stopping.promise);
  const result = signIn();
  const first = cancelSignIn();
  const second = cancelSignIn();
  stopping.resolve();
  pending.reject({ kind: "signInCancelled", message: "" });
  await Promise.all([first, second]);
  expect(await result).toBe(false);
  expect(api.cancelSignIn).toHaveBeenCalledTimes(1);
  expect(session.error).toBeNull();
  expect(session.signingIn).toBe(false);
});

test("cancelling during account reload keeps the list in sync without starting a game", async () => {
  const { activeAccount, cancelSignIn, signInToPlay } = await import("./accounts.svelte.ts");
  const reload = Promise.withResolvers<AccountList>();
  vi.mocked(api.signIn).mockResolvedValueOnce(first);
  vi.mocked(api.accounts).mockReturnValueOnce(reload.promise);
  vi.mocked(api.cancelSignIn).mockResolvedValueOnce();

  const ready = signInToPlay({ kind: "notSignedIn", message: "" });
  await vi.waitFor(() => expect(api.accounts).toHaveBeenCalledOnce());
  await cancelSignIn();
  reload.resolve(saved);

  expect(await ready).toBe(false);
  expect(activeAccount()).toEqual(first);
  expect(prepareAll).not.toHaveBeenCalled();
});

test("a late player name request cannot reopen a cancelled sign-in", async () => {
  const { cancelSignIn, signIn, session } = await import("./accounts.svelte.ts");
  const pending = Promise.withResolvers<never>();
  vi.mocked(api.signIn).mockReturnValueOnce(pending.promise);
  vi.mocked(api.cancelSignIn).mockResolvedValueOnce();
  const result = signIn();
  await cancelSignIn();
  pending.reject({ kind: "needsPlayerName", message: "" });
  expect(await result).toBe(false);
  expect(session.naming).toBeNull();
  expect(session.error).toBeNull();
});

test("a failed cancel can be retried while the original sign-in is pending", async () => {
  const { cancelSignIn, signIn, session } = await import("./accounts.svelte.ts");
  const pending = Promise.withResolvers<never>();
  vi.mocked(api.signIn).mockReturnValueOnce(pending.promise);
  vi.mocked(api.cancelSignIn).mockRejectedValueOnce(new Error("offline")).mockResolvedValueOnce();
  const result = signIn();
  await cancelSignIn();
  expect(session.signingIn).toBe(true);
  await cancelSignIn();
  pending.reject({ kind: "signInCancelled", message: "" });
  expect(await result).toBe(false);
  expect(api.cancelSignIn).toHaveBeenCalledTimes(2);
  expect(session.error).toBeNull();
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
