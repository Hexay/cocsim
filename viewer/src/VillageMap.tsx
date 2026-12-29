import { useCallback, useMemo, useRef, useState } from "react";
import type { Placeable } from "./api";
import type { Shows } from "./Arena";
import { circle, drawPatch, sector } from "./drawField";
import { Field, type Grip } from "./Field";
import type { Camera } from "./projection";
import type { VillageState } from "./useVillage";
import { type Village, asBattle, clashes, countOf, keyOf, pieceAt } from "./village";

interface VillageMapProps {
  state: VillageState;
  village: Village;
  /** what a click places */
  brush: Placeable | null;
  shows: Shows;
}

const GOOD = "#4cd96488";
const BAD = "#ff3b3099";
const CHOSEN = "#1f6feb77";

/** The village on its map: things are placed, dragged and chosen here. */
export function VillageMap({ state, village, brush, shows }: VillageMapProps) {
  const { things, chosen, setChosen, add, alter } = state;
  const still = useRef(0);
  const [spot, setSpot] = useState<[number, number] | null>(null);
  const [held, setHeld] = useState<{ id: number; dx: number; dy: number; x: number; y: number } | null>(null);
  const painting = useRef(false);
  const shown = useMemo(
    () => (held ? { ...village, pieces: village.pieces.map((p) => (p.id === held.id ? { ...p, x: held.x, y: held.y } : p)) } : village),
    [village, held],
  );
  const battle = useMemo(() => asBattle(shown, things), [shown, things]);
  const wrong = useMemo(() => clashes(shown, things), [shown, things]);

  const corner = (thing: Placeable, x: number, y: number): [number, number] =>
    [Math.round(x - thing.w / 2), Math.round(y - thing.h / 2)];
  const fits = useCallback((thing: Placeable, x: number, y: number) => {
    const tried = { id: -1, table: thing.table, name: thing.name, level: 1, x, y, other: false, settings: {}, rest: {} };
    return countOf(village, thing.name) < thing.count && !clashes({ ...village, pieces: [...village.pieces, tried] }, things).has(-1);
  }, [village, things]);
  const paint = (x: number, y: number) => {
    if (!brush) return;
    const [cx, cy] = corner(brush, x, y);
    setSpot([x, y]);
    if (!fits(brush, cx, cy)) return;
    add(brush, cx, cy, painting.current);
    painting.current = true;
  };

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

  const overlay = (g: CanvasRenderingContext2D, c: Camera) => {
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
    if (brush && spot) {
      const [x, y] = corner(brush, ...spot);
      drawPatch(g, c, x, y, brush.w, brush.h, fits(brush, x, y) ? GOOD : BAD);
    }
  };
  return (
    <div className="arena">
      <Field
        {...shows} hiddenThings battle={battle} sub={still} thought={undefined} grip={grip} overlay={overlay}
        onHover={(x, y) => { if (brush) setSpot([x, y]); }} onTap={() => setChosen(null)}
      />
    </div>
  );
}
