import { useEffect, useRef } from "react";

/** Whether Space means something else there: typing, opening a list, ticking a box. */
const usesSpace = (el: EventTarget | null) =>
  el instanceof HTMLSelectElement || el instanceof HTMLTextAreaElement || (el instanceof HTMLInputElement && el.type !== "range");

/** Calls `act` when Space is pressed anywhere on the page, unless a window is open over it. */
export function useSpaceKey(act: () => void) {
  const latest = useRef(act);
  useEffect(() => {
    latest.current = act;
  });
  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (e.code !== "Space" || usesSpace(e.target) || document.querySelector("dialog[open]")) return;
      // on both events, or a button that has the focus is pressed too
      e.preventDefault();
      if (e.type === "keydown" && !e.repeat) latest.current();
    };
    window.addEventListener("keydown", press);
    window.addEventListener("keyup", press);
    return () => {
      window.removeEventListener("keydown", press);
      window.removeEventListener("keyup", press);
    };
  }, []);
}
