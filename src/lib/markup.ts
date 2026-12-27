import DOMPurify from "dompurify";
import { marked } from "marked";

/** Mod authors supply these descriptions. Sanitize everything before showing it. */
export function renderMarkup(body: string, format: "markdown" | "html"): string {
  const html = format === "markdown" ? (marked.parse(body, { async: false }) as string) : body;
  return DOMPurify.sanitize(html, { FORBID_TAGS: ["style", "form", "iframe"] });
}
