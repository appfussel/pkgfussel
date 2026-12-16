import { tick } from "svelte";

/** Scrolls the selected row of `list` into view once it shows the new selection. */
export function selectedInView(list: HTMLElement | undefined) {
  tick().then(() => list?.querySelector(".selected")?.scrollIntoView({ block: "nearest" }));
}
