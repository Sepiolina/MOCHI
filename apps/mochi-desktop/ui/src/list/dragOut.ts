import { useEffect, useRef } from "react";
import type { PointerEvent } from "react";

/** How far, in pixels, the pointer moves with the button down before a drag starts. */
const THRESHOLD = 6;

export interface DragOut<T> {
  onPointerDown: (e: PointerEvent<HTMLElement>, row: T) => void;
}

interface Press<T> {
  x: number;
  y: number;
  id: number;
  row: T;
  /** Takes the window listeners away again. */
  stop: () => void;
}

/**
 * Drag entries out of the list onto the desktop or a file-manager window.
 * The webview names no path: `begin` asks Rust to extract the entries into a
 * folder of its own and to start the system's drag with those files. It is
 * given the row the drag started on (the caller decides whether the drag
 * carries the selection or that row alone), and returns `null` to do nothing.
 *
 * The press is followed on the window, not on the row: a quick move (towards
 * a second monitor, say) can carry the pointer off the row, out of the list or
 * out of the window between two pointer events, and the drag must still start.
 * Leaving the window with the button held starts it at once, however short
 * the distance the page saw.
 */
export function useDragOut<T>(begin: (row: T) => Promise<unknown> | null): DragOut<T> {
  const pressRef = useRef<Press<T> | null>(null);
  const busyRef = useRef(false);
  const beginRef = useRef(begin);
  useEffect(() => {
    beginRef.current = begin;
  });
  // A list that goes away mid-press leaves no listener behind.
  useEffect(() => () => pressRef.current?.stop(), []);

  const end = () => {
    pressRef.current?.stop();
    pressRef.current = null;
  };

  const start = (row: T) => {
    end();
    const running = beginRef.current(row);
    if (running === null) return;
    busyRef.current = true;
    document.body.classList.add("drag-preparing");
    void running.finally(() => {
      busyRef.current = false;
      document.body.classList.remove("drag-preparing");
    });
  };

  return {
    onPointerDown: (e, row) => {
      if (e.button !== 0 || e.pointerType === "touch" || busyRef.current) return;
      end();
      const id = e.pointerId;
      const onMove = (m: globalThis.PointerEvent) => {
        const p = pressRef.current;
        if (p === null || m.pointerId !== id) return;
        if ((m.buttons & 1) === 0) {
          end();
          return;
        }
        if (Math.abs(m.clientX - p.x) < THRESHOLD && Math.abs(m.clientY - p.y) < THRESHOLD) return;
        start(p.row);
      };
      // The pointer left the window with the button still down: that is a drag.
      const onOut = (o: globalThis.PointerEvent) => {
        const p = pressRef.current;
        if (p === null || o.pointerId !== id || o.relatedTarget !== null) return;
        if ((o.buttons & 1) === 0) {
          end();
          return;
        }
        start(p.row);
      };
      const onUp = (u: globalThis.PointerEvent) => {
        if (u.pointerId === id) end();
      };
      const onBlur = () => end();
      window.addEventListener("pointermove", onMove, true);
      window.addEventListener("pointerout", onOut, true);
      window.addEventListener("pointerup", onUp, true);
      window.addEventListener("pointercancel", onUp, true);
      window.addEventListener("blur", onBlur);
      pressRef.current = {
        x: e.clientX,
        y: e.clientY,
        id,
        row,
        stop: () => {
          window.removeEventListener("pointermove", onMove, true);
          window.removeEventListener("pointerout", onOut, true);
          window.removeEventListener("pointerup", onUp, true);
          window.removeEventListener("pointercancel", onUp, true);
          window.removeEventListener("blur", onBlur);
        },
      };
    },
  };
}
