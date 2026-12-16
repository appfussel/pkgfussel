import { api, errorMessage, type ProjectStyle, type Settings } from "./api";

export type ToastAction = { label: string; run: () => void };

export type Toast = {
  id: number;
  kind: "info" | "error" | "success";
  text: string;
  actions: ToastAction[];
};

export type ConsoleLine = { id: number; time: number; kind: "action" | "output" | "error"; text: string };

export type RunOptions = { quiet?: (error: unknown) => boolean | Promise<boolean> };

let nextId = 1;

/** Settings, toasts, the console and the action in progress, shared by the whole window. */
class AppState {
  settings = $state<Settings>({});
  toasts = $state<Toast[]>([]);
  consoleLines = $state<ConsoleLine[]>([]);
  busy = $state<string | null>(null);
  /** How far the busy action is, when it works through a list in parts. */
  progress = $state<{ done: number; total: number } | null>(null);
  #cancelled = false;
  /** Stops the running command, while one runs. */
  onCancel: (() => void) | null = null;

  /** Loads the settings. */
  start() {
    api.getSettings().then((s) => (this.settings = s));
  }

  log = (kind: ConsoleLine["kind"], text: string) => {
    this.consoleLines = [...this.consoleLines.slice(-1999), { id: nextId++, time: Date.now(), kind, text }];
  };

  clearConsole = () => {
    this.consoleLines = [];
  };

  dismiss = (id: number) => {
    this.toasts = this.toasts.filter((x) => x.id !== id);
  };

  notify = (kind: Toast["kind"], text: string, action?: ToastAction | ToastAction[]) => {
    if (kind === "error") api.logError(text).catch(() => {});
    const id = nextId++;
    const actions = action ? [action].flat() : [];
    this.toasts = [...this.toasts.slice(-4), { id, kind, text, actions }];
    setTimeout(() => this.dismiss(id), actions.length ? 12000 : kind === "error" ? 10000 : 5000);
  };

  /**
   * Runs a user action: shows it as busy, logs it and reports errors. Resolves to undefined on
   * failure. `quiet` decides whether a failure is expected and needs no toast.
   */
  run = async <T>(label: string, action: () => Promise<T>, options?: RunOptions): Promise<T | undefined> => {
    this.busy = label;
    this.progress = null;
    this.#cancelled = false;
    this.log("action", label);
    try {
      return await action();
    } catch (e) {
      const message = errorMessage(e);
      this.log("error", message);
      if (options?.quiet && (await Promise.resolve(options.quiet(e)).catch(() => false))) return undefined;
      this.notify("error", `${label} failed: ${message}`);
      return undefined;
    } finally {
      this.busy = null;
      this.progress = null;
    }
  };

  /**
   * Runs `action` on `items` in parts of `size`, showing how far it got; inside `run`, so a long
   * list keeps the window responsive and can be cancelled between two parts.
   */
  inParts = async <T>(items: T[], size: number, action: (part: T[]) => Promise<unknown>) => {
    for (let done = 0; done < items.length; done += size) {
      if (this.#cancelled) throw new Error("Cancelled");
      if (items.length > size) this.progress = { done, total: items.length };
      await action(items.slice(done, done + size));
    }
  };

  /** Stops a list worked through in parts after the current part. */
  cancel = () => {
    this.#cancelled = true;
    this.onCancel?.();
  };

  /** Takes the settings as the backend has them now; it changes some itself (recent and trusted projects). */
  reloadSettings = async () => {
    this.settings = await api.getSettings();
  };

  saveSettings = async (s: Settings) => {
    await api.saveSettings(s);
    this.settings = s;
  };

  /** Changes the settings as the backend has them now, so nothing it changed itself gets lost. */
  updateSettings = async (change: (s: Settings) => Settings) => this.saveSettings(change(await api.getSettings()));

  /** The look of the project at `root`, if it has one. */
  styleOf = (root: string): ProjectStyle | undefined => this.settings.projectStyles?.[root];

  setStyle = (root: string, style: ProjectStyle) =>
    this.updateSettings((s) => {
      const { [root]: _, ...rest } = s.projectStyles ?? {};
      const empty = !style.image && !style.background && !style.color;
      return { ...s, projectStyles: empty ? rest : { ...rest, [root]: style } };
    });
}

export const app = new AppState();
