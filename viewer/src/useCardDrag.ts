import { type MouseEvent, type PointerEvent, useRef, useState } from "react";

/** What dragging a card does. Places are in pixels of the window. */
export interface CardDrag {
  /** whether it can be dropped there */
  move: (x: number, y: number) => boolean;
  drop: (x: number, y: number) => void;
  cancel: () => void;
}

/** Pixels before a press on a card becomes a drag. */
const START = 8;

/** Lets a card be dragged off its bar. A drag that ends on the card itself is a click. */
export function useCardDrag(drag: CardDrag | undefined) {
  const from = useRef<{ x: number; y: number; carrying: boolean } | null>(null);
  const dropped = useRef(false);
  const [carried, setCarried] = useState<{ x: number; y: number; fits: boolean } | null>(null);

  const end = () => {
    const carrying = from.current?.carrying ?? false;
    from.current = null;
    setCarried(null);
    return carrying;
  };
  const handlers = drag && {
    onPointerDown(e: PointerEvent<HTMLButtonElement>) {
      if (e.button !== 0) return;
      from.current = { x: e.clientX, y: e.clientY, carrying: false };
      // from the start: a quick hand is off the card before the first move is told
      e.currentTarget.setPointerCapture(e.pointerId);
    },
    onPointerMove(e: PointerEvent<HTMLButtonElement>) {
      const start = from.current;
      if (!start) return;
      const [x, y] = [e.clientX, e.clientY];
      if (!start.carrying) {
        if (Math.hypot(x - start.x, y - start.y) < START) return;
        start.carrying = true;
      }
      setCarried({ x, y, fits: drag.move(x, y) });
    },
    onPointerUp(e: PointerEvent<HTMLButtonElement>) {
      if (!end()) return;
      dropped.current = !e.currentTarget.contains(document.elementFromPoint(e.clientX, e.clientY));
      if (!dropped.current) return drag.cancel();
      // the stray click, if there is one, comes before this
      window.setTimeout(() => { dropped.current = false; });
      drag.drop(e.clientX, e.clientY);
    },
    onPointerCancel() {
      if (end()) drag.cancel();
    },
  };
  /** Some browsers also send a click to the card a drag began on, which may have changed by then. */
  const onClickCapture = (e: MouseEvent) => {
    if (dropped.current) e.stopPropagation();
  };
  return { carried, handlers: { ...handlers, onClickCapture } };
}
