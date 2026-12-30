import { type ReactNode, type Ref, useCallback, useImperativeHandle, useMemo, useRef, useState } from "react";
import type { Placeable } from "./api";
import type { Shows } from "./Arena";
import { circle, drawPatch, sector } from "./drawField";
import { Field } from "./Field";
import { type Camera, toScreen } from "./projection";
import type { VillageState } from "./useVillage";
import { type Piece, type Village, asBattle, clashes, countOf, keyOf, pieceAt } from "./village";
import type { Grip, TileAt } from "./useMapPointer";

/** Holds something new over the map until it is dropped. Places are in pixels of the window. */
export interface Carrier {
  /** whether it fits there */
  carry: (thing: Placeable, x: number, y: number) => boolean;
  drop: () => void;
  cancel: () => void;
}

interface VillageMapProps {
  ref: Ref<Carrier>;
  state: VillageState;
  village: Village;
  /** what a click places */
  brush: Placeable | null;
  shows: Shows;
  /** shown beside the chosen piece */
  children: ReactNode;
}

const GOOD = "#4cd96488";
const BAD = "#ff3b3099";
const CHOSEN = "#1f6feb77";
const TRIED = -1;
const tried = (thing: Placeable, x: number, y: number): Piece =>
  ({ id: TRIED, table: thing.table, name: thing.name, level: thing.top, x, y, other: false, settings: {}, rest: {} });
/** Pixels between the bubble and the piece, and the window's top and bottom, where other controls are. */
const [GAP, TOP, BOTTOM] = [14, 76, 190];

/** The village on its map: things are placed, dragged and chosen here. */
export function VillageMap({ ref, state, village, brush, shows, children }: VillageMapProps) {
  const { things, chosen, setChosen, add, alter } = state;
  const still = useRef(0);
  const bubble = useRef<HTMLDivElement>(null);
  const [spot, setSpot] = useState<[number, number] | null>(null);
  const [held, setHeld] = useState<{ id: number; dx: number; dy: number; x: number; y: number } | null>(null);
  const painting = useRef(false);
  const tiles = useRef<TileAt>(null);
  const [carried, setCarried] = useState<{ thing: Placeable; x: number; y: number; fits: boolean } | null>(null);
  const shown = useMemo(() => {
    if (carried) return { ...village, pieces: [...village.pieces, tried(carried.thing, carried.x, carried.y)] };
    return held ? { ...village, pieces: village.pieces.map((p) => (p.id === held.id ? { ...p, x: held.x, y: held.y } : p)) } : village;
  }, [village, held, carried]);
  const battle = useMemo(() => asBattle(shown, things), [shown, things]);
  const wrong = useMemo(() => clashes(shown, things), [shown, things]);

  const corner = (thing: Placeable, x: number, y: number): [number, number] =>
    [Math.round(x - thing.w / 2), Math.round(y - thing.h / 2)];
  const fits = useCallback((thing: Placeable, x: number, y: number) => {
    const pieces = [...village.pieces, tried(thing, x, y)];
    return countOf(village, thing.name) < thing.count && !clashes({ ...village, pieces }, things).has(TRIED);
  }, [village, things]);
  const paint = (x: number, y: number) => {
    if (!brush) return;
    const [cx, cy] = corner(brush, x, y);
    setSpot([x, y]);
    if (!fits(brush, cx, cy)) return;
    add(brush, cx, cy, painting.current);
    painting.current = true;
  };

  useImperativeHandle(ref, () => ({
    carry: (thing, px, py) => {
      const at = tiles.current?.(px, py);
      if (!at) {
        setCarried(null);
        return false;
      }
      const [x, y] = corner(thing, ...at);
      const good = fits(thing, x, y);
      setCarried((c) => (c && c.thing === thing && c.x === x && c.y === y ? c : { thing, x, y, fits: good }));
      return good;
    },
    drop: () => {
      if (carried?.fits) add(carried.thing, carried.x, carried.y, false);
      setCarried(null);
    },
    cancel: () => setCarried(null),
  }));

  const grip: Grip = {
    take: (x, y) => {
      if (brush) {
        painting.current = false;
        paint(x, y);
        return true;
      }
      const piece = pieceAt(village, things, x, y);
      if (!piece) return false;
      setChosen(piece.id);
      setHeld({ id: piece.id, dx: x - piece.x, dy: y - piece.y, x: piece.x, y: piece.y });
      return true;
    },
    move: (x, y) => {
      if (brush) return brush.name === "Wall" ? paint(x, y) : undefined;
      setHeld((h) => h && { ...h, x: Math.round(x - h.dx), y: Math.round(y - h.dy) });
    },
    drop: () => {
      const piece = held && village.pieces.find((p) => p.id === held.id);
      if (piece && !wrong.has(piece.id) && (piece.x !== held.x || piece.y !== held.y)) alter(piece.id, { x: held.x, y: held.y });
      setHeld(null);
    },
  };

  /** Keeps the bubble beside its piece as the map moves. */
  const place = (c: Camera) => {
    const [box, piece] = [bubble.current, village.pieces.find((p) => p.id === chosen)];
    const thing = piece && things.get(keyOf(piece));
    if (!box || !thing) return;
    const [right, middle] = toScreen(c, piece.x + thing.w, piece.y);
    const [left] = toScreen(c, piece.x, piece.y + thing.h);
    const x = right + GAP + box.offsetWidth < c.width ? right + GAP : Math.max(left - GAP - box.offsetWidth, GAP);
    const y = Math.max(Math.min(middle - box.offsetHeight / 2, c.height - BOTTOM - box.offsetHeight), TOP);
    box.style.transform = `translate(${Math.round(x)}px, ${Math.round(y)}px)`;
  };

  const overlay = (g: CanvasRenderingContext2D, c: Camera) => {
    place(c);
    for (const p of shown.pieces) {
      const thing = things.get(keyOf(p));
      if (!thing || (p.id !== chosen && !wrong.has(p.id))) continue;
      drawPatch(g, c, p.x, p.y, thing.w, thing.h, wrong.has(p.id) ? BAD : CHOSEN);
      const range = p.other ? thing.otherRange : thing.range;
      if (p.id !== chosen || !range) continue;
      const [x, y] = [p.x + thing.w / 2, p.y + thing.h / 2];
      if (thing.cone === null) circle(g, c, x, y, range);
      else sector(g, c, x, y, range, p.settings.aim ?? 0, thing.cone);
      [g.strokeStyle, g.lineWidth] = ["#fffc", 2];
      g.stroke();
    }
    if (carried) {
      if (carried.fits) drawPatch(g, c, carried.x, carried.y, carried.thing.w, carried.thing.h, GOOD);
    } else if (brush && spot) {
      const [x, y] = corner(brush, ...spot);
      drawPatch(g, c, x, y, brush.w, brush.h, fits(brush, x, y) ? GOOD : BAD);
    }
  };
  return (
    <div className="arena">
      <Field
        {...shows} hiddenThings battle={battle} sub={still} thought={undefined} grip={grip} tiles={tiles} overlay={overlay}
        onHover={(x, y) => { if (brush) setSpot([x, y]); }} onTap={() => setChosen(null)}
      />
      {children && !held && !carried && <div className="bubble" ref={bubble}>{children}</div>}
    </div>
  );
}
