import { mount } from "svelte";
import App from "./App.svelte";
import { api, errorMessage } from "./lib/api";
import { app } from "./lib/app.svelte";
import { initTheme } from "uifussel/lib/theme";
import "uifussel/styles/index.css";
import "./styles/index.css";

initTheme();

// Errors no toast reports still go to the log file, for bug reports.
window.addEventListener("error", (e) => api.logError(e.error instanceof Error && e.error.stack ? e.error.stack : e.message).catch(() => {}));
window.addEventListener("unhandledrejection", (e) =>
  api.logError(`Unhandled: ${e.reason instanceof Error && e.reason.stack ? e.reason.stack : errorMessage(e.reason)}`).catch(() => {}),
);

// The webview's own menu (Inspect, Reload) is no use here; text fields keep theirs for copy and paste.
window.addEventListener("contextmenu", (e) => {
  const target = e.target as HTMLElement | null;
  if (target?.closest("input, textarea, [contenteditable='true']")) return;
  if (window.getSelection()?.toString()) return;
  e.preventDefault();
});

app.start();
mount(App, { target: document.getElementById("app")! });
