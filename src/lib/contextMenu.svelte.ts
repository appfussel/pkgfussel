import type { IconType } from "./icons";
import { popupOpened } from "./popup";

/** `preview` runs while the pointer is on the item. A `disabled` text says why, next to the label. */
export type MenuItem = { label: string; run: () => void; preview?: () => void; disabled?: boolean | string; danger?: boolean; icon?: IconType } | "separator";

/** The text of the first check that holds, for `MenuItem.disabled`; false when none does. */
export const unless = (...checks: [boolean, string][]): string | false => checks.find(([failed]) => failed)?.[1] ?? false;

/** `maxHeight` makes a long menu scroll instead of growing. */
/** `onClose` learns whether an item was picked. */
export type MenuOptions = { maxHeight?: number; onClose?: (picked: boolean) => void };

type MenuState = { x: number; y: number; items: MenuItem[] } & MenuOptions;

class ContextMenu {
  menu = $state<MenuState | null>(null);
  private release = () => {};

  /** Opens the menu at the mouse; call it from a `contextmenu` handler. */
  open = (e: MouseEvent, items: MenuItem[], options: MenuOptions = {}) => {
    e.preventDefault();
    e.stopPropagation();
    this.menu = { x: e.clientX, y: e.clientY, items, ...options };
    this.release = popupOpened(this.close);
  };

  /** Opens the menu at a point, e.g. below the button that shows it. */
  openAt = (x: number, y: number, items: MenuItem[], options: MenuOptions = {}) => {
    this.menu = { x, y, items, ...options };
    this.release = popupOpened(this.close);
  };

  close = (picked = false) => {
    const done = this.menu?.onClose;
    this.menu = null;
    this.release();
    done?.(picked);
  };
}

export const contextMenu = new ContextMenu();
