import { type RefObject, useEffect, useRef } from "react";
import type { Art } from "./art";
import { Batch } from "./batch";
import { drawBattle, drawGround } from "./drawField";
import { History } from "./history";
import { TILE, momentAt } from "./playback";
import { type Camera, type View, makeCamera, toMap } from "./projection";
import { drawStage } from "./stage";
import type { Battle } from "./useGame";

interface FieldProps {
  battle: Battle;
  sub: RefObject<number>;
  view: View;
  art: Art | undefined;
  thought: number | "chosen" | undefined;
  hiddenThings: boolean;
  ranges: boolean;
  onTap: (x: number, y: number) => void;
}

const DRAG = 5;
/** Fills the window with the scenery, whose edges the game never shows. */
const CLOSE = 1.12;
const BEYOND = [0.05, 0.08, 0.04] as const;

/** Two canvases: the scene, and over it what explains the scene. */
export function Field({ battle, sub, view, art, thought, hiddenThings, ranges, onTap }: FieldProps) {
  const under = useRef<HTMLCanvasElement>(null);
  const over = useRef<HTMLCanvasElement>(null);
  const batch = useRef<Batch | null>(null);
  const camera = useRef<Camera>(makeCamera(1, 1, view));
  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);

  useEffect(() => {
    camera.current = { ...camera.current, view, zoom: art && view === "isometric" ? CLOSE : 1, panX: 0, panY: 0 };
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
      for (const surface of [scene, notes]) {
        if (surface.width !== Math.round(width * ratio) || surface.height !== Math.round(height * ratio)) {
          [surface.width, surface.height] = [Math.round(width * ratio), Math.round(height * ratio)];
        }
      }
      g.setTransform(ratio, 0, 0, ratio, 0, 0);
      g.clearRect(0, 0, width, height);
      const moment = momentAt(battle.frames, battle.decisions, sub.current);
      if (moment) {
        if (used && batch.current) {
          history.update(battle.frames);
          batch.current.begin(width, height, BEYOND);
          drawStage(batch.current, c, { art: used, layout: battle.layout, history, hiddenThings, flying }, moment);
        } else {
          drawGround(g, c);
        }
        const kind = thought === "chosen" ? moment.decision?.kind : thought;
        drawBattle(g, c, { layout: battle.layout, moment, thought: kind, hiddenThings, ranges, flying, art: used });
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
      const next = Math.min(Math.max(c.zoom * Math.exp(-e.deltaY / 500), 0.7), 6);
      const [x, y] = [e.offsetX - c.width / 2, e.offsetY - c.height / 2];
      c.panX = x - ((x - c.panX) * next) / c.zoom;
      c.panY = y - ((y - c.panY) * next) / c.zoom;
      c.zoom = next;
    };
    el.addEventListener("wheel", zoom, { passive: false });
    return () => el.removeEventListener("wheel", zoom);
  }, []);

  return (
    <>
      <canvas ref={under} className="field" aria-hidden="true" />
      <canvas
        ref={over}
        className="field notes"
        aria-label="The battle"
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          drag.current = { x: e.clientX, y: e.clientY, moved: false };
        }}
        onPointerMove={(e) => {
          const from = drag.current;
          if (!from || (!from.moved && Math.hypot(e.clientX - from.x, e.clientY - from.y) < DRAG)) return;
          camera.current.panX += e.clientX - from.x;
          camera.current.panY += e.clientY - from.y;
          drag.current = { x: e.clientX, y: e.clientY, moved: true };
        }}
        onPointerUp={(e) => {
          const from = drag.current;
          drag.current = null;
          if (!from || from.moved) return;
          const box = e.currentTarget.getBoundingClientRect();
          const [x, y] = toMap(camera.current, e.clientX - box.left, e.clientY - box.top);
          onTap(x * TILE, y * TILE);
        }}
      />
    </>
  );
}
