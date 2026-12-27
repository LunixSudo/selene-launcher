import { preloadSkinViewer } from "./skin-texture.ts";
import { activeAccount } from "./state/accounts.svelte.ts";

/**
 * If the profile has no skin, wait for the player to pick a saved skin before starting the preview.
 */
export function preloadAccountViewer() {
  if (activeAccount()?.skin) preloadSkinViewer();
}

export const sections = [
  {
    href: "/",
    label: "nav.instances",
    icon: "M4.5 4.5h6v6h-6zM13.5 4.5h6v6h-6zM4.5 13.5h6v6h-6zM13.5 13.5h6v6h-6z",
  },
  {
    href: "/modpacks",
    label: "nav.modpacks",
    icon: "M12 3.5 19.5 7.5v9L12 20.5 4.5 16.5v-9zM4.5 7.5 12 11.5l7.5-4M12 11.5v9",
  },
  {
    href: "/skins",
    label: "nav.skins",
    icon: "M9 4 4.5 6.5 6 10.5l2-.6V20h8V9.9l2 .6 1.5-4L15 4c-.4 1.5-1.6 2.5-3 2.5S9.4 5.5 9 4z",
  },
  {
    href: "/servers",
    label: "social.servers",
    icon: "M4 4h16v6H4zM4 14h16v6H4zM7 7h.01M7 17h.01",
  },
  {
    href: "/friends",
    label: "social.friends",
    icon: "M9 11a3.25 3.25 0 1 0 0-6.5A3.25 3.25 0 0 0 9 11zM3.5 19.5c.5-3.2 2.7-5 5.5-5s5 1.8 5.5 5M15.5 4.8a3.25 3.25 0 0 1 0 6M17.5 14.8c1.6.7 2.7 2.3 3 4.7",
  },
] as const;
