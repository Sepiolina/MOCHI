// Item check boxes (owner request 2026-12-25): a check box in front of every entry of a file
// list, off by default. A per-computer convenience kept in localStorage, like the animations;
// every window follows a change made in another.
import { useSyncExternalStore } from "react";

export const CHECKBOXES_KEY = "mochi.checkboxes";

function saved(): boolean {
  try {
    return window.localStorage.getItem(CHECKBOXES_KEY) === "on";
  } catch {
    return false;
  }
}

let current = typeof window === "undefined" ? false : saved();
const listeners = new Set<() => void>();

export function getCheckboxes(): boolean {
  return current;
}

/** Show or hide the check boxes. `persist` is false when following another window's change. */
export function setCheckboxes(next: boolean, persist = true): void {
  if (persist) {
    try {
      window.localStorage.setItem(CHECKBOXES_KEY, next ? "on" : "off");
    } catch {
      // Not remembered; the choice still applies until the app closes.
    }
  }
  if (next === current) return;
  current = next;
  for (const l of [...listeners]) l();
}

if (typeof window !== "undefined") {
  window.addEventListener("storage", (e) => {
    if (e.key === CHECKBOXES_KEY && (e.newValue === "on" || e.newValue === "off")) {
      setCheckboxes(e.newValue === "on", false);
    }
  });
}

function subscribe(l: () => void): () => void {
  listeners.add(l);
  return () => {
    listeners.delete(l);
  };
}

export function useCheckboxes(): boolean {
  return useSyncExternalStore(subscribe, getCheckboxes, getCheckboxes);
}
