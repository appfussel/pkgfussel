let current: (() => void) | null = null;

/**
 * Only one popup or menu is open at a time: call this when one opens, and the one open before closes.
 * The returned function is for the popup's own cleanup once it closes.
 */
export const popupOpened = (close: () => void) => {
  const before = current;
  current = close;
  if (before && before !== close) before();
  return () => {
    if (current === close) current = null;
  };
};
