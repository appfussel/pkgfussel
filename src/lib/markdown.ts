import { openUrl } from "@tauri-apps/plugin-opener";
import DOMPurify from "dompurify";
import { marked } from "marked";

/** Markdown as HTML without scripts, event handlers or frames: the text comes from the internet. */
export function renderMarkdown(text: string): string {
  return DOMPurify.sanitize(marked.parse(text, { async: false, gfm: true }), { FORBID_TAGS: ["style", "form", "input", "button"] });
}

/** For `onclick` around rendered Markdown: links open in the browser, the window never navigates away. */
export function openLinks(e: MouseEvent) {
  const link = (e.target as HTMLElement).closest("a");
  if (!link) return;
  e.preventDefault();
  const href = link.getAttribute("href") ?? "";
  if (/^https?:\/\//i.test(href)) openUrl(href);
  else if (href.startsWith("#")) link.ownerDocument.getElementById(decodeURIComponent(href.slice(1)))?.scrollIntoView();
}
