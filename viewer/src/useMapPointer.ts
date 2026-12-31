import { type PointerEvent, type RefObject, useEffect, useImperativeHandle, useRef } from "react";
import { type Camera, type Pixel, leastZoom, pinch, toMap, zoomAt } from "./projection";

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

interface Press extends Pixel {
  doing: "waiting" | "moving" | "holding" | "repeating";
  timer: number;
}

/** What the pointer does on the map: taps, taps by holding, moving the map, zooming, and holding things. */
export function useMapPointer(canvas: RefObject<HTMLCanvasElement | null>, camera: RefObject<Camera>, wants: MapPointer) {
  const press = useRef<Press | null>(null);
  /** by pointer id, where each is that is down */
  const fingers = useRef(new Map<number, Pixel>());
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
      zoomAt(c, next, spotX, spotY);
      last = now;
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
  const spot = (e: PointerEvent): Pixel => ({ x: e.clientX, y: e.clientY });
  const onCanvas = ({ x, y }: Pixel): Pixel => {
    const box = canvas.current!.getBoundingClientRect();
    return { x: x - box.left, y: y - box.top };
  };
  const release = () => {
    const from = press.current;
    window.clearTimeout(from?.timer);
    press.current = null;
    return from;
  };
  /** Ends what a finger was doing without a tap. */
  const stop = () => {
    const from = release();
    if (from?.doing === "holding") wants.grip?.drop();
    else if (from) wants.onLift?.();
  };
  /** Takes a finger away. After a pinch the one that stays moves the map on. Returns whether it was a pinch. */
  const lift = (id: number): boolean => {
    const pinched = fingers.current.size > 1;
    fingers.current.delete(id);
    const [stays] = fingers.current.values();
    if (pinched && stays && fingers.current.size === 1) press.current = { ...stays, doing: "moving", timer: 0 };
    return pinched;
  };

  return {
    onPointerDown(e: PointerEvent<HTMLCanvasElement>) {
      if (e.button !== 0) return;
      e.currentTarget.setPointerCapture(e.pointerId);
      fingers.current.set(e.pointerId, spot(e));
      if (fingers.current.size > 1) return stop();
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
      const before = fingers.current.get(e.pointerId);
      if (before) fingers.current.set(e.pointerId, spot(e));
      if (before && fingers.current.size > 1) {
        const other = [...fingers.current].find(([id]) => id !== e.pointerId)![1];
        const [was, is, still] = [before, spot(e), other].map(onCanvas) as [Pixel, Pixel, Pixel];
        return pinch(camera.current, [was, still], [is, still], [farthest(camera.current), CLOSEST]);
      }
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
    onPointerUp(e: PointerEvent<HTMLCanvasElement>) {
      if (lift(e.pointerId)) return;
      const from = release();
      if (from?.doing === "holding") wants.grip?.drop();
      else if (from?.doing === "waiting") wants.onTap(...tileAt(from));
    },
    onPointerCancel(e: PointerEvent<HTMLCanvasElement>) {
      if (!lift(e.pointerId)) stop();
    },
  };
}
