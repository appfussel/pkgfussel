import type { Component } from "svelte";
import FormDialog from "../components/FormDialog.svelte";

export type Field =
  | { name: string; label: string; type?: "text" | "password" | "textarea"; value?: string; placeholder?: string }
  | { name: string; label: string; type: "checkbox"; value?: boolean }
  | { name: string; label: string; type: "select"; value?: string; options: { value: string; label: string }[] };

export type Values = Record<string, string | boolean>;

export type FormRequest = { title: string; text?: string; fields: Field[]; confirm?: string; danger?: boolean };

type Open = { id: number; component: Component<any>; props: Record<string, unknown> };

let nextId = 1;

class Dialogs {
  open = $state<Open[]>([]);

  /**
   * Shows `component` with the props `props(close)` gives; `close` removes it and resolves the promise.
   * The result type comes from `close`: `(close: (go: boolean) => void) => …`; void when not annotated.
   */
  show = <P extends Record<string, any>, T = void>(component: Component<P>, props: (close: (value: T) => void) => P): Promise<T> =>
    new Promise<T>((resolve) => {
      const id = nextId++;
      const close = (value: T) => {
        this.open = this.open.filter((d) => d.id !== id);
        resolve(value);
      };
      this.open = [...this.open, { id, component, props: props(close) }];
    });

  form = (request: FormRequest) => this.show(FormDialog, (close: (values: Values | null) => void) => ({ request, close }));

  confirm = async (title: string, text: string, confirmLabel = "OK", danger = false) =>
    (await this.form({ title, text, fields: [], confirm: confirmLabel, danger })) !== null;
}

export const dialogs = new Dialogs();
