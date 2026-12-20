// The drag-out gesture: when a press on a row becomes a drag. The press is followed on the
// window, so a fast move that leaves the row, the list or the window still starts the drag
// (moving files to a second monitor). jsdom has no layout; events carry the coordinates.
import { act, fireEvent, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";

import { useDragOut } from "./dragOut";

function List({ begin }: { begin: (row: string) => Promise<unknown> | null }) {
  const drag = useDragOut(begin);
  return (
    <div>
      <div data-testid="row" onPointerDown={(e) => drag.onPointerDown(e, "a.txt")}>
        a.txt
      </div>
      <div data-testid="elsewhere">sidebar</div>
    </div>
  );
}

function setup(result: Promise<unknown> | null = Promise.resolve(null)) {
  const begin = vi.fn<(row: string) => Promise<unknown> | null>(() => result);
  render(<List begin={begin} />);
  return { begin, row: screen.getByTestId("row"), elsewhere: screen.getByTestId("elsewhere") };
}

const press = { pointerId: 1, button: 0, buttons: 1, pointerType: "mouse" };

test("a move past the threshold that lands outside the row starts the drag", () => {
  const { begin, row, elsewhere } = setup();
  fireEvent.pointerDown(row, { ...press, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(elsewhere, { ...press, clientX: 400, clientY: 12 });
  expect(begin).toHaveBeenCalledTimes(1);
  expect(begin).toHaveBeenCalledWith("a.txt");
});

test("moves outside the window still arrive at the window and start the drag", () => {
  const { begin, row } = setup();
  fireEvent.pointerDown(row, { ...press, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(window, { ...press, clientX: 3000, clientY: 10 });
  expect(begin).toHaveBeenCalledTimes(1);
});

test("leaving the window with the button down starts the drag at once", () => {
  const { begin, row } = setup();
  fireEvent.pointerDown(row, { ...press, clientX: 10, clientY: 10 });
  fireEvent.pointerOut(row, { ...press, clientX: 12, clientY: 10, relatedTarget: null });
  expect(begin).toHaveBeenCalledTimes(1);
});

test("leaving the row for another element is not leaving the window", () => {
  const { begin, row, elsewhere } = setup();
  fireEvent.pointerDown(row, { ...press, clientX: 10, clientY: 10 });
  fireEvent.pointerOut(row, { ...press, clientX: 12, clientY: 10, relatedTarget: elsewhere });
  expect(begin).not.toHaveBeenCalled();
});

test("a small move is a click, not a drag", () => {
  const { begin, row } = setup();
  fireEvent.pointerDown(row, { ...press, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(row, { ...press, clientX: 14, clientY: 13 });
  fireEvent.pointerUp(row, { ...press, buttons: 0, clientX: 14, clientY: 13 });
  fireEvent.pointerMove(window, { ...press, clientX: 300, clientY: 10 });
  expect(begin).not.toHaveBeenCalled();
});

test("a move with the button already up ends the press", () => {
  const { begin, row } = setup();
  fireEvent.pointerDown(row, { ...press, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(window, { ...press, buttons: 0, clientX: 300, clientY: 10 });
  fireEvent.pointerMove(window, { ...press, clientX: 300, clientY: 10 });
  expect(begin).not.toHaveBeenCalled();
});

test("right button and touch presses never drag", () => {
  const { begin, row } = setup();
  fireEvent.pointerDown(row, { ...press, button: 2, buttons: 2, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(window, { ...press, buttons: 2, clientX: 300, clientY: 10 });
  fireEvent.pointerDown(row, { ...press, pointerType: "touch", clientX: 10, clientY: 10 });
  fireEvent.pointerMove(window, { ...press, pointerType: "touch", clientX: 300, clientY: 10 });
  expect(begin).not.toHaveBeenCalled();
});

test("one drag at a time, and the progress cursor while it is prepared", async () => {
  let finish = () => {};
  const running = new Promise<null>((resolve) => {
    finish = () => resolve(null);
  });
  const { begin, row } = setup(running);
  fireEvent.pointerDown(row, { ...press, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(window, { ...press, clientX: 300, clientY: 10 });
  expect(document.body).toHaveClass("drag-preparing");
  // Further moves of the same press, and a new press while preparing, start nothing.
  fireEvent.pointerMove(window, { ...press, clientX: 600, clientY: 10 });
  fireEvent.pointerDown(row, { ...press, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(window, { ...press, clientX: 300, clientY: 10 });
  expect(begin).toHaveBeenCalledTimes(1);
  await act(async () => {
    finish();
    await running;
  });
  expect(document.body).not.toHaveClass("drag-preparing");
});

test("a begin that declines leaves no progress cursor", () => {
  const { begin, row } = setup(null);
  fireEvent.pointerDown(row, { ...press, clientX: 10, clientY: 10 });
  fireEvent.pointerMove(window, { ...press, clientX: 300, clientY: 10 });
  expect(begin).toHaveBeenCalledTimes(1);
  expect(document.body).not.toHaveClass("drag-preparing");
});
