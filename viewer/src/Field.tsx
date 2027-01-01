import { type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { type Arriving, asUnits, drawLandings, fetchArmy, stillArriving } from "./arriving";
import type { Art } from "./art";
import { Batch } from "./batch";
import { type Shown, drawBattle, drawGround, hasNotes } from "./drawField";
import { History } from "./history";
import { Loading } from "./Loading";
import { momentAt } from "./playback";
import { type Camera, type View, keepInScene, makeCamera } from "./projection";
import { type RedGround, drawRedGround, strengthOf } from "./redGround";
import { isCoarse, pixelRatio } from "./screen";
import { drawStage } from "./stage";
import type { Battle } from "./useGame";
import { type MapPointer, useMapPointer } from "./useMapPointer";

interface FieldProps extends MapPointer {
  battle: Pick<Battle, "frames" | "decisions" | "layout">;
  sub: RefObject<number>;
  view: View;
  art: Art | undefined;
  thought: number | "chosen" | undefined;
  hiddenThings: boolean;
  ranges: boolean;
  arriving?: readonly Arriving[];
  /** pixels the map starts higher than the middle, for the controls below it */
  raised?: number;
  /** the ground no troop can be put on, and when one was last refused */
  red?: { ground: RedGround; refusedAt: number } | null;
  /** drawn over everything */
  overlay?: (g: CanvasRenderingContext2D, c: Camera) => void;
}

const RAISED = 50;
const ZOOM = 0.7;
const BEYOND = [0.07, 0.078, 0.09] as const;
const NONE: readonly Arriving[] = [];

/** Two canvases: the scene, and over it what explains the scene. */
export function Field({ battle, sub, view, art, thought, hiddenThings, ranges, red = null, overlay, arriving = NONE, raised = RAISED, ...pointer }: FieldProps) {
  const under = useRef<HTMLCanvasElement>(null);
  const over = useRef<HTMLCanvasElement>(null);
  const batch = useRef<Batch | null>(null);
  const camera = useRef<Camera>(makeCamera(1, 1, view));
  const extra = useRef(overlay);
  const redLatest = useRef(red);
  const comingLatest = useRef(arriving);
  /** later villages fill in piece by piece, over the one before */
  const shownOnce = useRef(false);
  const [ready, setReady] = useState(!art || view !== "isometric");
  const handlers = useMapPointer(over, camera, pointer);
  useLayoutEffect(() => {
    [extra.current, redLatest.current, comingLatest.current] = [overlay, red, arriving];
  }, [overlay, red, arriving]);

  useEffect(() => () => batch.current?.release(), []);

  useEffect(() => {
    const el = over.current!;
    const fit = () => {
      camera.current = { ...makeCamera(el.clientWidth, el.clientHeight, view), zoom: ZOOM, panY: -raised };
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
  }, [view, art, raised]);

  useEffect(() => {
    const [scene, notes] = [under.current!, over.current!];
    const g = notes.getContext("2d")!;
    // the game's art is drawn for one view only
    const used = view === "isometric" ? art : undefined;
    if (used) batch.current ??= new Batch(scene, used.atlas, isCoarse());
    const history = new History();
    const flying = new Set(battle.layout.flying);
    if (used) fetchArmy(used, battle.layout);
    let [handle, whole] = [0, false];
    /** what the picture on screen was made of */
    let drawn: readonly unknown[] = [];
    let noted = true;
    const draw = () => {
      handle = requestAnimationFrame(draw);
      if (!whole && used && !used.hasVillage(battle.layout.buildings) && !shownOnce.current) return;
      if (!whole) [whole, shownOnce.current] = [true, true];
      const [ratio, width, height] = [pixelRatio(), notes.clientWidth, notes.clientHeight];
      const c = camera.current;
      [c.width, c.height] = [width, height];
      if (used) keepInScene(c);
      const strength = redLatest.current ? strengthOf(performance.now() - redLatest.current.refusedAt) : 0;
      const pending = batch.current?.pending ?? false;
      const makes = [
        sub.current, battle.frames.length, c.zoom, c.panX, c.panY, width, height, ratio, strength, used?.loaded, extra.current, comingLatest.current,
      ];
      if (!pending && makes.every((v, i) => v === drawn[i])) {
        if (!used || batch.current?.appeared()) setReady(true);
        return;
      }
      drawn = pending ? [] : makes;
      for (const surface of [scene, notes]) {
        if (surface.width !== Math.round(width * ratio) || surface.height !== Math.round(height * ratio)) {
          [surface.width, surface.height] = [Math.round(width * ratio), Math.round(height * ratio)];
        }
      }
      const now = momentAt(battle.frames, battle.decisions, sub.current);
      const coming = now ? stillArriving(comingLatest.current, now.frame.sub) : NONE;
      const moment = now && coming.length ? { ...now, units: [...now.units, ...asUnits(battle.layout, coming)] } : now;
      const red = redLatest.current && strength > 0 ? { ground: redLatest.current.ground, strength } : null;
      const shown: Shown | undefined = moment && {
        layout: battle.layout, moment, thought: thought === "chosen" ? moment.decision?.kind : thought, hiddenThings, ranges, flying, art: used,
      };
      const notable = coming.length > 0 || extra.current !== undefined || (shown !== undefined && hasNotes(shown));
      if (notable || noted) {
        g.setTransform(ratio, 0, 0, ratio, 0, 0);
        g.clearRect(0, 0, width, height);
      }
      noted = notable;
      if (moment && shown) {
        if (used && batch.current) {
          history.update(battle.frames);
          batch.current.begin(width, height, BEYOND);
          drawStage(batch.current, c, { art: used, layout: battle.layout, history, hiddenThings, flying, red }, moment);
        } else {
          drawGround(g, c);
          if (red) drawRedGround(g, c, red.ground, red.strength);
        }
        if (notable) drawBattle(g, c, shown);
        drawLandings(g, c, coming);
        extra.current?.(g, c);
      }
      if (!used || batch.current?.appeared()) setReady(true);
    };
    draw();
    return () => cancelAnimationFrame(handle);
  }, [battle, sub, view, art, thought, hiddenThings, ranges]);

  return (
    <>
      <canvas ref={under} className="field" aria-hidden="true" />
      <canvas ref={over} className="field notes" aria-label="The battle" {...handlers} />
      {!ready && <Loading text="Loading the village" />}
    </>
  );
}
