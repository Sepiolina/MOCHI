// Appearance (owner request 2026-12-23): light, dark, or as the system; applied to the page at
// once, remembered on this computer, and followed by the other windows.
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test, vi } from "vitest";

import { audit } from "../test/audit";
import { Theme } from "./Theme";
import { THEME_KEY, getTheme, setTheme } from "./themeChoice";

afterEach(() => {
  setTheme("system");
  window.localStorage.clear();
  vi.unstubAllGlobals();
  vi.resetModules();
});

test("starts as the system, and a choice applies to the page at once and is remembered", async () => {
  const user = userEvent.setup();
  render(<Theme />);
  const select = screen.getByTestId("theme-select");
  expect(select).toHaveValue("system");
  expect(document.documentElement.dataset.theme).toBe("light");
  expect(audit()).toEqual([]);
  await user.selectOptions(select, "dark");
  expect(document.documentElement.dataset.theme).toBe("dark");
  expect(window.localStorage.getItem(THEME_KEY)).toBe("dark");
  await user.selectOptions(select, "light");
  expect(document.documentElement.dataset.theme).toBe("light");
});

test("another window's change is followed, and nonsense is ignored", () => {
  render(<Theme />);
  act(() => {
    window.dispatchEvent(new StorageEvent("storage", { key: THEME_KEY, newValue: "dark" }));
  });
  expect(getTheme()).toBe("dark");
  expect(screen.getByTestId("theme-select")).toHaveValue("dark");
  act(() => {
    window.dispatchEvent(new StorageEvent("storage", { key: THEME_KEY, newValue: "purple" }));
  });
  expect(getTheme()).toBe("dark");
});

test("as the system follows the system while the app is open; an explicit choice does not", async () => {
  let onChange = () => {};
  const query = {
    matches: true,
    addEventListener: (_: string, l: () => void) => {
      onChange = l;
    },
  };
  vi.stubGlobal("matchMedia", () => query);
  vi.resetModules();
  const fresh = await import("./themeChoice");
  expect(document.documentElement.dataset.theme).toBe("dark");
  query.matches = false;
  onChange();
  expect(document.documentElement.dataset.theme).toBe("light");
  fresh.setTheme("light");
  query.matches = true;
  onChange();
  expect(document.documentElement.dataset.theme).toBe("light");
});
