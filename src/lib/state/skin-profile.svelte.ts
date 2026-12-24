import { api, type SkinProfile } from "#lib/api.ts";

const FRESH_MS = 60_000;
let latest = $state.raw<SkinProfile | null>(null);
let expires = 0;
let pending: { id: string; result: Promise<void> } | undefined;

export function currentSkinProfile(id: string | undefined): SkinProfile | null {
  return latest?.id === id ? latest : null;
}

export function clearSkinProfile() {
  pending = undefined;
  latest = null;
  expires = 0;
}

export function rememberSkinProfile(profile: SkinProfile) {
  pending = undefined;
  latest = profile;
  expires = Date.now() + FRESH_MS;
}

export function refreshSkinProfile(id: string): Promise<void> {
  if (pending?.id === id) return pending.result;
  if (latest?.id === id && Date.now() < expires) return Promise.resolve();
  const result = api
    .skinProfile(id)
    .then((profile) => {
      if (pending?.result === result && profile.id === id) rememberSkinProfile(profile);
    })
    .finally(() => {
      if (pending?.result === result) pending = undefined;
    });
  pending = { id, result };
  return result;
}
