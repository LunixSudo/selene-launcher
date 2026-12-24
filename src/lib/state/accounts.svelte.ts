import { type Account, api, type CommandError, isCommandError } from "#lib/api.ts";
import { t } from "#lib/i18n/index.svelte.ts";
import { prepareAll } from "./instances.svelte";
import { clearSkinProfile } from "./skin-profile.svelte.ts";
import { toast } from "./toasts.svelte.ts";

export const session = $state({
  accounts: [] as Account[],
  active: null as string | null,
  loading: true,
  loadFailed: false,
  changing: false,
  signingIn: false,
  error: null as CommandError | null,
  /** Asks for a player name: for a new account that has none, or to change the active one. */
  naming: null as "create" | "change" | null,
  /** Accounts that Microsoft needs to authenticate again. */
  expired: [] as string[],
});

/** Set while the user stops a sign-in from the launcher, which needs no message. */
let cancelling = false;
let pendingCancel: Promise<void> | undefined;

export function activeAccount(): Account | undefined {
  return session.accounts.find((account) => account.id === session.active);
}

// A skin refresh may have started before the player changed accounts.
let revision = 0;

export async function loadAccounts(): Promise<boolean> {
  const read = ++revision;
  session.loading = true;
  try {
    const list = await api.accounts();
    if (read !== revision) return false;
    session.accounts = list.accounts;
    session.active = list.active;
    session.loadFailed = false;
    return true;
  } catch {
    if (read === revision) session.loadFailed = true;
    return false;
  } finally {
    if (read === revision) session.loading = false;
  }
}

/** Resolves to whether an account is ready to play. */
export async function signIn(): Promise<boolean> {
  if (session.signingIn || session.changing) return false;
  session.signingIn = true;
  session.error = null;
  if (pendingCancel) await pendingCancel;
  cancelling = false;
  try {
    const account = await api.signIn();
    clearSkinProfile();
    session.expired = session.expired.filter((id) => id !== account.id);
    const loaded = await loadAccounts();
    if (cancelling || !loaded || session.active !== account.id) return false;
    void prepareAll();
    return true;
  } catch (error) {
    if (cancelling) return false;
    if (isCommandError(error) && error.kind === "needsPlayerName") {
      session.naming = "create";
    } else {
      session.error = isCommandError(error) ? error : { kind: "core", message: String(error) };
    }
    return false;
  } finally {
    session.signingIn = false;
  }
}

/** Opens the sign-in when a start needs it, remembering an account whose sign-in ran out. */
export function signInToPlay(reason: CommandError): Promise<boolean> {
  if (
    reason.kind === "sessionExpired" &&
    session.active &&
    !session.expired.includes(session.active)
  ) {
    session.expired.push(session.active);
  }
  return signIn();
}

export function cancelSignIn(): Promise<void> {
  if (pendingCancel) return pendingCancel;
  cancelling = true;
  pendingCancel = api
    .cancelSignIn()
    .catch(() => {
      cancelling = false;
      toast({ kind: "error", title: t("account.menu"), body: t("errors.core") });
    })
    .finally(() => {
      pendingCancel = undefined;
    });
  return pendingCancel;
}

export async function signOut(id: string) {
  if (session.changing || session.signingIn) return;
  session.changing = true;
  try {
    await api.signOut(id);
    if (session.active === id) {
      clearSkinProfile();
      session.active = null;
    }
    session.accounts = session.accounts.filter((account) => account.id !== id);
    session.expired = session.expired.filter((entry) => entry !== id);
    await loadAccounts();
  } catch {
    toast({ kind: "error", title: t("account.menu"), body: t("account.signOutFailed") });
  } finally {
    session.changing = false;
  }
}

export async function switchAccount(id: string) {
  if (session.changing || session.signingIn || id === session.active) return;
  session.changing = true;
  try {
    await api.setActiveAccount(id);
    revision++;
    session.loading = false;
    session.loadFailed = false;
    clearSkinProfile();
    session.active = id;
  } catch {
    toast({ kind: "error", title: t("account.menu"), body: t("account.switchFailed") });
  } finally {
    session.changing = false;
  }
}

/** Gives the player its name: finishes a sign-in that needed one, or renames the player. */
export async function savePlayerName(name: string) {
  if (session.naming === "create") {
    await api.createPlayer(name);
    await loadAccounts();
    void prepareAll();
  } else {
    if (!session.active) throw new Error(t("errors.notSignedIn"));
    await api.changeName(session.active, name);
    clearSkinProfile();
    await loadAccounts();
  }
  session.naming = null;
}
