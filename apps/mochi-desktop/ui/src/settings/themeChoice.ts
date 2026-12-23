// Appearance (owner request 2026-12-23): light, dark, or as the operating system says. A
// per-computer convenience kept in localStorage, like the language and the animations; every
// window follows a change made in another, and "As the system" follows the system while open.
//
// The colours in use are put on <html data-theme="light|dark">; styles.css holds one set of
// tokens for each. Imported by main.tsx before the first render, so no window starts light and
// then turns dark.
import { useSyncExternalStore } from "react";

export type ThemeChoice = "system" | "light" | "dark";

export const THEME_KEY = "mochi.theme";

export function isThemeChoice(v: unknown): v is ThemeChoice {
  return v === "system" || v === "light" || v === "dark";
}

function saved(): ThemeChoice {
  try {
    const v = window.localStorage.getItem(THEME_KEY);
    return isThemeChoice(v) ? v : "system";
  } catch {
    return "system";
  }
}

// Not in jsdom, so optional.
const systemDark: MediaQueryList | undefined =
  typeof window === "undefined" ? undefined : (window.matchMedia as typeof window.matchMedia | undefined)?.("(prefers-color-scheme: dark)");

let current: ThemeChoice = typeof window === "undefined" ? "system" : saved();
const listeners = new Set<() => void>();

function apply() {
  if (typeof document === "undefined") return;
  document.documentElement.dataset.theme = current === "system" ? (systemDark?.matches ? "dark" : "light") : current;
}
apply();
systemDark?.addEventListener("change", apply);

export function getTheme(): ThemeChoice {
  return current;
}

/** Change the choice. `persist` is false when following another window's change. */
export function setTheme(next: ThemeChoice, persist = true): void {
  if (persist) {
    try {
      window.localStorage.setItem(THEME_KEY, next);
    } catch {
      // Not remembered; the choice still applies until the app closes.
    }
  }
  if (next === current) return;
  current = next;
  apply();
  for (const l of [...listeners]) l();
}

if (typeof window !== "undefined") {
  window.addEventListener("storage", (e) => {
    if (e.key === THEME_KEY && isThemeChoice(e.newValue)) setTheme(e.newValue, false);
  });
}

function subscribe(l: () => void): () => void {
  listeners.add(l);
  return () => {
    listeners.delete(l);
  };
}

export function useTheme(): ThemeChoice {
  return useSyncExternalStore(subscribe, getTheme, getTheme);
}
