import { type PointerEvent, type RefObject, useEffect, useRef } from "react";
import type { Art } from "./art";
import { Batch } from "./batch";
import { drawBattle, drawGround } from "./drawField";
import { History } from "./history";
import { TILE, momentAt } from "./playback";
import { type Camera, type View, keepInScene, makeCamera, toMap } from "./projection";
import { type RedGround, drawRedGround, strengthOf } from "./redGround";
import { drawStage } from "./stage";
import type { Battle } from "./useGame";

/** Takes the pointer from the map while something on it is held. Places are in tiles. */
export interface Grip {
  take: (x: number, y: number) => boolean;
  move: (x: number, y: number) => void;
  drop: () => void;
}

interface FieldProps {
  battle: Pick<Battle, "frames" | "decisions" | "layout">;
  sub: RefObject<number>;
  view: View;
  art: Art | undefined;
  thought: number | "chosen" | undefined;
  hiddenThings: boolean;
  ranges: boolean;
  /** in 1/512 tile */
  onTap: (x: number, y: number) => void;
  grip?: Grip;
  /** where the pointer is when it holds nothing */
  onHover?: (x: number, y: number) => void;
  /** the ground no troop can be put on, and when one was last refused */
  red?: { ground: RedGround; refusedAt: number } | null;
  /** drawn over everything */
  overlay?: (g: CanvasRenderingContext2D, c: Camera) => void;
}

/** Pixels a click may slide before it moves the map instead: a quick hand slides a few. */
const DRAG = 16;
/** Pixels the map starts higher than the middle, for the controls below it. */
const RAISED = 50;
const [FARTHEST, CLOSEST] = [0.7, 6];
const BEYOND = [0.05, 0.08, 0.04] as const;

/** Two canvases: the scene, and over it what explains the scene. */
export function Field({ battle, sub, view, art, thought, hiddenThings, ranges, onTap, grip, onHover, red = null, overlay }: FieldProps) {
  const under = useRef<HTMLCanvasElement>(null);
  const over = useRef<HTMLCanvasElement>(null);
  const batch = useRef<Batch | null>(null);
  const camera = useRef<Camera>(makeCamera(1, 1, view));
  const drag = useRef<{ x: number; y: number; moved: boolean; held: boolean } | null>(null);
  const extra = useRef(overlay);
  const redLatest = useRef(red);
  useEffect(() => {
    [extra.current, redLatest.current] = [overlay, red];
  }, [overlay, red]);

  useEffect(() => {
    const el = over.current!;
    const fit = () => {
      camera.current = { ...makeCamera(el.clientWidth, el.clientHeight, view), zoom: FARTHEST, panY: -RAISED };
      if (art && view === "isometric") keepInScene(camera.current);
      else camera.current.zoom = 1;
    };
    let width = el.clientWidth;
    const watch = new ResizeObserver(() => {
      if (Math.abs(el.clientWidth - width) > width / 4) fit();
      width = el.clientWidth;
    });
    fit();
    watch.observe(el);
    return () => watch.disconnect();
  }, [view, art]);

  useEffect(() => {
    const [scene, notes] = [under.current!, over.current!];
    const g = notes.getContext("2d")!;
    // the game's art is drawn for one view only
    const used = view === "isometric" ? art : undefined;
    if (used) batch.current ??= new Batch(scene, used.atlas);
    const history = new History();
    const flying = new Set(battle.layout.flying);
    let handle = 0;
    const draw = () => {
      const [ratio, width, height] = [window.devicePixelRatio || 1, notes.clientWidth, notes.clientHeight];
      const c = camera.current;
      [c.width, c.height] = [width, height];
      if (used) keepInScene(c);
      for (const surface of [scene, notes]) {
        if (surface.width !== Math.round(width * ratio) || surface.height !== Math.round(height * ratio)) {
          [surface.width, surface.height] = [Math.round(width * ratio), Math.round(height * ratio)];
        }
      }
      g.setTransform(ratio, 0, 0, ratio, 0, 0);
      g.clearRect(0, 0, width, height);
      const moment = momentAt(battle.frames, battle.decisions, sub.current);
      const strength = redLatest.current ? strengthOf(performance.now() - redLatest.current.refusedAt) : 0;
      const red = redLatest.current && strength > 0 ? { ground: redLatest.current.ground, strength } : null;
      if (moment) {
        if (used && batch.current) {
          history.update(battle.frames);
          batch.current.begin(width, height, BEYOND);
          drawStage(batch.current, c, { art: used, layout: battle.layout, history, hiddenThings, flying, red }, moment);
        } else {
          drawGround(g, c);
          if (red) drawRedGround(g, c, red.ground, red.strength);
        }
        const kind = thought === "chosen" ? moment.decision?.kind : thought;
        drawBattle(g, c, { layout: battle.layout, moment, thought: kind, hiddenThings, ranges, flying, art: used });
        extra.current?.(g, c);
      }
      handle = requestAnimationFrame(draw);
    };
    draw();
    return () => cancelAnimationFrame(handle);
  }, [battle, sub, view, art, thought, hiddenThings, ranges]);

  useEffect(() => {
    const el = over.current!;
    const zoom = (e: WheelEvent) => {
      e.preventDefault();
      const c = camera.current;
      const next = Math.min(Math.max(c.zoom * Math.exp(-e.deltaY / 500), FARTHEST), CLOSEST);
      const [x, y] = [e.offsetX - c.width / 2, e.offsetY - c.height / 2];
      c.panX = x - ((x - c.panX) * next) / c.zoom;
      c.panY = y - ((y - c.panY) * next) / c.zoom;
      c.zoom = next;
    };
    el.addEventListener("wheel", zoom, { passive: false });
    return () => el.removeEventListener("wheel", zoom);
  }, []);

  const tileAt = (e: PointerEvent<HTMLCanvasElement>, { x, y } = { x: e.clientX, y: e.clientY }) => {
    const box = e.currentTarget.getBoundingClientRect();
    return toMap(camera.current, x - box.left, y - box.top);
  };
  return (
    <>
      <canvas ref={under} className="field" aria-hidden="true" />
      <canvas
        ref={over}
        className="field notes"
        aria-label="The battle"
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { x: e.clientX, y: e.clientY, moved: false, held: grip?.take(...tileAt(e)) ?? false };
        }}
        onPointerMove={(e) => {
          const from = drag.current;
          if (!from) return onHover?.(...tileAt(e));
          if (from.held) return grip?.move(...tileAt(e));
          if (!from.moved && Math.hypot(e.clientX - from.x, e.clientY - from.y) < DRAG) return;
          if (from.moved) {
            camera.current.panX += e.clientX - from.x;
            camera.current.panY += e.clientY - from.y;
          }
          drag.current = { x: e.clientX, y: e.clientY, moved: true, held: false };
        }}
        onPointerUp={(e) => {
          const from = drag.current;
          drag.current = null;
          if (from?.held) return grip?.drop();
          if (!from || from.moved) return;
          const [x, y] = tileAt(e, from);
          onTap(x * TILE, y * TILE);
        }}
      />
    </>
  );
}
