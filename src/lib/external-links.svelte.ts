import { openUrl } from "@tauri-apps/plugin-opener";
import type { Attachment } from "svelte/attachments";

interface LinkIssue {
  address?: string;
}

export const browserLink = $state<{ issue?: LinkIssue }>({});
let latest = 0;

export function webAddress(href: string) {
  try {
    const url = new URL(href);
    if (url.protocol !== "https:" && url.protocol !== "http:") return undefined;
    return url.username || url.password ? undefined : url.href;
  } catch {
    return undefined;
  }
}

export async function openExternal(href: string) {
  const request = ++latest;
  const address = webAddress(href);
  browserLink.issue = undefined;
  if (!address) {
    browserLink.issue = {};
    return;
  }
  try {
    await openUrl(address);
  } catch {
    if (request === latest) browserLink.issue = { address };
  }
}

export const externalLinks: Attachment<HTMLElement> = (node) => {
  const open = (event: MouseEvent) => {
    if (event.type === "auxclick" && event.button !== 1) return;
    if (!(event.target instanceof Element)) return;
    const link = event.target.closest("a[href]");
    if (!link || !node.contains(link)) return;
    event.preventDefault();
    const href = link.getAttribute("href");
    if (!href) return;
    if (href.startsWith("#")) {
      if (href.length > 1)
        node.querySelector(`#${CSS.escape(href.slice(1))}`)?.scrollIntoView({ block: "nearest" });
      return;
    }
    void openExternal(href);
  };
  node.addEventListener("click", open);
  node.addEventListener("auxclick", open);
  return () => {
    node.removeEventListener("click", open);
    node.removeEventListener("auxclick", open);
  };
};
