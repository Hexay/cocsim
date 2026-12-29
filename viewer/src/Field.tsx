import { type RefObject, useEffect, useRef } from "react";
import { drawBattle, drawGround } from "./drawField";
import { TILE, momentAt } from "./playback";
import { type Camera, type View, makeCamera, toMap } from "./projection";
import type { Battle } from "./useGame";

interface FieldProps {
  battle: Battle;
  sub: RefObject<number>;
  view: View;
  thought: number | "chosen" | undefined;
  hiddenThings: boolean;
  ranges: boolean;
  onTap: (x: number, y: number) => void;
}

const DRAG = 5;

export function Field({ battle, sub, view, thought, hiddenThings, ranges, onTap }: FieldProps) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const camera = useRef<Camera>(makeCamera(1, 1, view));
  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);

  useEffect(() => {
    const el = canvas.current!;
    const g = el.getContext("2d")!;
    const ground = document.createElement("canvas");
    let [handle, groundKey] = [0, ""];
    camera.current = { ...camera.current, view, zoom: 1, panX: 0, panY: 0 };
    const draw = () => {
      const [ratio, width, height] = [window.devicePixelRatio || 1, el.clientWidth, el.clientHeight];
      const c = camera.current;
      [c.width, c.height] = [width, height];
      const key = [ratio, ...Object.values(c)].join();
      if (key !== groundKey) {
        groundKey = key;
        for (const surface of [el, ground]) [surface.width, surface.height] = [width * ratio, height * ratio];
        const under = ground.getContext("2d")!;
        under.scale(ratio, ratio);
        drawGround(under, c);
      }
      g.setTransform(1, 0, 0, 1, 0, 0);
      g.drawImage(ground, 0, 0);
      g.scale(ratio, ratio);
      const moment = momentAt(battle.frames, battle.decisions, sub.current);
      if (moment) {
        const kind = thought === "chosen" ? moment.decision?.kind : thought;
        drawBattle(g, c, { layout: battle.layout, moment, thought: kind, hiddenThings, ranges });
      }
      handle = requestAnimationFrame(draw);
    };
    draw();
    return () => cancelAnimationFrame(handle);
  }, [battle, sub, view, thought, hiddenThings, ranges]);

  useEffect(() => {
    const el = canvas.current!;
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
    <canvas
      ref={canvas}
      className="field"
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
  );
}
