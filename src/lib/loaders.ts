import type { Loader, LoaderRelease } from "#lib/api.ts";
import { t } from "#lib/i18n/index.svelte.ts";

export const LOADERS: Loader[] = ["fabric", "neoforge", "forge", "quilt"];

export const LOADER_NAMES: Record<Loader, string> = {
  fabric: "Fabric",
  quilt: "Quilt",
  forge: "Forge",
  neoforge: "NeoForge",
};

/** Use Forge's recommended build by default. Fall back to the latest stable build. */
export function preferredRelease(releases: LoaderRelease[]): LoaderRelease | undefined {
  return (
    releases.find((release) => release.recommended) ??
    releases.find((release) => release.stable) ??
    releases[0]
  );
}

/** Whether `releaseOptions` hides any beta builds by default. */
export function hasHiddenBetas(releases: LoaderRelease[]): boolean {
  const preferred = preferredRelease(releases);
  return releases.some((release) => !release.stable && release !== preferred);
}

/**
 * Mark the preferred build and the betas in the list. Hide betas unless `showBetas` is on. Always
 * include the preferred build and `keep`, the current selection.
 */
export function releaseOptions(
  releases: LoaderRelease[],
  showBetas: boolean,
  keep?: string,
): { value: string; label: string }[] {
  const preferred = preferredRelease(releases);
  return releases
    .filter(
      (release) => showBetas || release.stable || release === preferred || release.version === keep,
    )
    .map((release) => ({
      value: release.version,
      label:
        release === preferred
          ? `${release.version} (${t("create.recommended")})`
          : release.stable
            ? release.version
            : `${release.version} (${t("create.unstable")})`,
    }));
}
