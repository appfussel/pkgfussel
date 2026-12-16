/** A JSON value kept in localStorage; read and write it through `value`. */
export function stored<T>(key: string, initial: T): { value: T } {
  let value = $state<T>(load());
  function load(): T {
    try {
      const raw = localStorage.getItem(key);
      return raw === null ? initial : (JSON.parse(raw) as T);
    } catch {
      return initial;
    }
  }
  return {
    get value() {
      return value;
    },
    set value(next: T) {
      value = next;
      localStorage.setItem(key, JSON.stringify(next));
    },
  };
}
