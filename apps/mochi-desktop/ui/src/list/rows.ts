import type { KeyboardEvent, MouseEvent, PointerEvent as ReactPointerEvent } from "react";

import type { DragOut } from "./dragOut";
import type { Selection } from "./selection";

/** Whether an event landed on a row's check box (`EntryCells`), when those are shown. */
export function onRowCheck(target: EventTarget | null): boolean {
  return target instanceof Element && target.closest(".row-check") !== null;
}

/** The handlers a row of a file list shares: select, open, drag out. */
export function rowHandlers<T extends { key: string | null }>(
  sel: Selection<T>,
  row: T,
  index: number,
  open: () => void,
  drag: DragOut<T>,
  /** Enter opens the row (a folder, or a file to preview); otherwise Enter, like Space, selects it. */
  opensOnEnter: boolean,
) {
  return {
    // The check box adds the row or takes it away, as Ctrl with a click does.
    onClick: (e: MouseEvent) =>
      sel.click(row, index, onRowCheck(e.target) ? { ctrlKey: true, metaKey: false, shiftKey: e.shiftKey } : e),
    // A right-click on a row outside the selection selects it first, as in a
    // file manager. The list around the rows opens the menu.
    onContextMenu: () => sel.ensure(row, index),
    // Two quick clicks on the check box are two ticks, not an open.
    onDoubleClick: (e: MouseEvent) => {
      if (!onRowCheck(e.target)) open();
    },
    onKeyDown: (e: KeyboardEvent) => {
      if (e.key === "Enter" && opensOnEnter) {
        e.preventDefault();
        open();
      }
    },
    onPointerDown: (e: ReactPointerEvent<HTMLElement>) => {
      if (!onRowCheck(e.target)) drag.onPointerDown(e, row);
    },
  };
}

/**
 * Ctrl+A selects the folder, Escape selects nothing, Backspace goes up,
 * Delete removes (MOCHI only).
 */
export function listKeys(
  e: KeyboardEvent,
  handlers: { all: () => void; none: () => boolean; up: () => void; remove?: () => void },
) {
  // Keys typed in a text field are its own; the select-all check box has no use for these.
  if (e.target instanceof HTMLInputElement && e.target.type !== "checkbox") return;
  if (e.key === "Escape") {
    // Only when there is a selection to drop: otherwise Escape is for whatever else listens.
    if (handlers.none()) e.preventDefault();
  } else if ((e.ctrlKey || e.metaKey) && (e.key === "a" || e.key === "A")) {
    e.preventDefault();
    handlers.all();
  } else if (e.key === "Backspace" && !e.ctrlKey && !e.metaKey) {
    e.preventDefault();
    handlers.up();
  } else if (e.key === "Delete" && handlers.remove) {
    e.preventDefault();
    handlers.remove();
  }
}
