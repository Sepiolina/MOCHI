// Item check boxes (owner request 2026-12-25): off until turned on, applied at once,
// remembered on this computer, and followed by the other windows.
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, expect, test } from "vitest";

import { audit } from "../test/audit";
import { Checkboxes } from "./Checkboxes";
import { CHECKBOXES_KEY, getCheckboxes, setCheckboxes } from "./checkboxChoice";

afterEach(() => {
  act(() => setCheckboxes(false));
  window.localStorage.clear();
});

test("starts off, and the switch turns them on and off and is remembered", async () => {
  const user = userEvent.setup();
  render(<Checkboxes />);
  const toggle = screen.getByRole("checkbox", { name: "Item check boxes" });
  expect(toggle).not.toBeChecked();
  expect(audit()).toEqual([]);
  await user.click(toggle);
  expect(toggle).toBeChecked();
  expect(getCheckboxes()).toBe(true);
  expect(window.localStorage.getItem(CHECKBOXES_KEY)).toBe("on");
  await user.click(toggle);
  expect(getCheckboxes()).toBe(false);
  expect(window.localStorage.getItem(CHECKBOXES_KEY)).toBe("off");
});

test("another window's change is followed, and nonsense is ignored", () => {
  render(<Checkboxes />);
  const from = (newValue: string) =>
    act(() => {
      window.dispatchEvent(new StorageEvent("storage", { key: CHECKBOXES_KEY, newValue }));
    });
  from("on");
  expect(screen.getByTestId("checkboxes-switch")).toBeChecked();
  from("sideways");
  expect(getCheckboxes()).toBe(true);
});
