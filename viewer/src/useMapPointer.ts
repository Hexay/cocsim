import { type PointerEvent, type RefObject, useEffect, useImperativeHandle, useRef } from "react";
import { type Camera, leastZoom, toMap } from "./projection";

/** Takes the pointer from the map while something on it is held. Places are in tiles. */
export interface Grip {
  take: (x: number, y: number) => boolean;
  move: (x: number, y: number) => void;
  drop: () => void;
}

/** The tile at a pixel of the window, if the map is what is there. */
export type TileAt = (x: number, y: number) => [number, number] | undefined;

/** Places are in tiles. */
export interface MapPointer {
  onTap: (x: number, y: number) => void;
  /** the button went down, for a tap or to move the map */
  onPress?: (x: number, y: number) => void;
  /** no tap came of it */
  onLift?: () => void;
  /** holding the button taps again and again */
  repeats?: boolean;
  grip?: Grip;
  /** where the pointer is when it holds nothing */
  onHover?: (x: number, y: number) => void;
  /** filled in for what is dragged onto the map from elsewhere */
  tiles?: RefObject<TileAt | null>;
}

/** Pixels a click may slide before it moves the map instead: a quick hand slides a few. */
const DRAG = 16;
const [HOLD_MS, REPEAT_MS] = [280, 110];
const [FARTHEST, CLOSEST] = [0.7, 6];
/** How long the zoom takes to go two thirds of the way to where the wheel turned it. */
const GLIDE_MS = 60;

/** A drawn scene ends sooner than the plain map does. */
const farthest = (c: Camera) => Math.max(FARTHEST, c.view === "isometric" ? leastZoom(c) : 0);

interface Press {
  x: number;
  y: number;
  doing: "waiting" | "moving" | "holding" | "repeating";
  timer: number;
}

/** What the pointer does on the map: taps, taps by holding, moving the map, zooming, and holding things. */
export function useMapPointer(canvas: RefObject<HTMLCanvasElement | null>, camera: RefObject<Camera>, wants: MapPointer) {
  const press = useRef<Press | null>(null);
  const latest = useRef(wants);
  useEffect(() => {
    latest.current = wants;
  });

  useEffect(() => {
    const el = canvas.current!;
    let [goal, spotX, spotY, last, handle] = [0, 0, 0, 0, 0];
    const glide = (now: number) => {
      const c = camera.current;
      const share = 1 - Math.exp(-(now - last) / GLIDE_MS);
      const near = Math.abs(goal / c.zoom - 1) < 0.002;
      const next = near ? goal : c.zoom * (goal / c.zoom) ** share;
      const [x, y] = [spotX - c.width / 2, spotY - c.height / 2];
      c.panX = x - ((x - c.panX) * next) / c.zoom;
      c.panY = y - ((y - c.panY) * next) / c.zoom;
      [c.zoom, last] = [next, now];
      handle = near ? 0 : requestAnimationFrame(glide);
    };
    const zoom = (e: WheelEvent) => {
      e.preventDefault();
      const from = handle ? goal : camera.current.zoom;
      goal = Math.min(Math.max(from * Math.exp(-e.deltaY / 500), farthest(camera.current)), CLOSEST);
      [spotX, spotY] = [e.offsetX, e.offsetY];
      if (handle) return;
      last = performance.now();
      handle = requestAnimationFrame(glide);
    };
    el.addEventListener("wheel", zoom, { passive: false });
    return () => {
      el.removeEventListener("wheel", zoom);
      cancelAnimationFrame(handle);
      window.clearTimeout(press.current?.timer);
    };
  }, [canvas, camera]);

  const tileAt = ({ x, y }: { x: number; y: number }) => {
    const box = canvas.current!.getBoundingClientRect();
    return toMap(camera.current, x - box.left, y - box.top);
  };
  useImperativeHandle(wants.tiles, () => (x, y) => (document.elementFromPoint(x, y) === canvas.current ? tileAt({ x, y }) : undefined));
  const spot = (e: PointerEvent) => ({ x: e.clientX, y: e.clientY });
  const release = () => {
    const from = press.current;
    window.clearTimeout(from?.timer);
    press.current = null;
    return from;
  };

  return {
    onPointerDown(e: PointerEvent<HTMLCanvasElement>) {
      if (e.button !== 0 || press.current) return;
      e.currentTarget.setPointerCapture(e.pointerId);
      const at = tileAt(spot(e));
      const held = wants.grip?.take(...at) ?? false;
      const now: Press = { ...spot(e), doing: held ? "holding" : "waiting", timer: 0 };
      press.current = now;
      if (held) return;
      wants.onPress?.(...at);
      if (!wants.repeats) return;
      const again = () => {
        if (!latest.current.repeats) return;
        now.doing = "repeating";
        latest.current.onTap(...tileAt(now));
        now.timer = window.setTimeout(again, REPEAT_MS);
      };
      now.timer = window.setTimeout(again, HOLD_MS);
    },
    onPointerMove(e: PointerEvent<HTMLCanvasElement>) {
      const from = press.current;
      if (!from) return wants.onHover?.(...tileAt(spot(e)));
      if (from.doing === "holding") return wants.grip?.move(...tileAt(spot(e)));
      if (from.doing === "waiting") {
        if (Math.hypot(e.clientX - from.x, e.clientY - from.y) < DRAG) return;
        window.clearTimeout(from.timer);
        from.doing = "moving";
        wants.onLift?.();
      } else if (from.doing === "moving") {
        camera.current.panX += e.clientX - from.x;
        camera.current.panY += e.clientY - from.y;
      }
      Object.assign(from, spot(e));
    },
    onPointerUp() {
      const from = release();
      if (from?.doing === "holding") wants.grip?.drop();
      else if (from?.doing === "waiting") wants.onTap(...tileAt(from));
    },
    onPointerCancel() {
      const from = release();
      if (from?.doing === "holding") wants.grip?.drop();
      else if (from) wants.onLift?.();
    },
  };
}
