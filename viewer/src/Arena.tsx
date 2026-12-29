import { type RefObject, useMemo, useState } from "react";
import type { Tap } from "./api";
import type { Art } from "./art";
import { Field, type Grip } from "./Field";
import { TILE, momentAt } from "./playback";
import type { View } from "./projection";
import type { RedGround } from "./redGround";
import { Score } from "./Score";
import { drawTaps, tapAt } from "./tapMarks";
import type { Battle } from "./useGame";

export interface Shows {
  view: View;
  art: Art | undefined;
  hiddenThings: boolean;
  ranges: boolean;
}

interface ArenaProps {
  battle: Battle;
  sub: RefObject<number>;
  shownSub: number;
  shows: Shows;
  title?: string;
  thought: number | "chosen" | undefined;
  onTap: (x: number, y: number) => void;
  red?: { ground: RedGround; refusedAt: number } | null;
  /** for changing the battle's taps on the map */
  taps?: { chosen: number | null; onChoose: (tap: number | null) => void; onChange: (taps: Tap[]) => void };
}

/** One battle's map with its score. */
export function Arena({ battle, sub, shownSub, shows, title, thought, onTap, red, taps }: ArenaProps) {
  const [held, setHeld] = useState<{ tap: number; x: number; y: number; moved: boolean } | null>(null);
  const shown = useMemo(
    () => (held ? battle.taps.map((t, i) => (i === held.tap && held.moved ? { ...t, where: [held.x, held.y] as [number, number] } : t)) : battle.taps),
    // the list is replaced as the battle plays on
    [held, battle, battle.taps],
  );
  const grip: Grip | undefined = taps && {
    take: (x, y) => {
      const tap = tapAt(battle.taps, x, y);
      if (tap === undefined) return false;
      taps.onChoose(tap);
      setHeld({ tap, x, y, moved: false });
      return true;
    },
    move: (x, y) => setHeld((h) => h && { ...h, x: Math.round(x * TILE), y: Math.round(y * TILE), moved: true }),
    drop: () => {
      if (held?.moved) taps.onChange(shown);
      setHeld(null);
    },
  };
  const moment = momentAt(battle.frames, battle.decisions, shownSub);
  return (
    <div className="arena">
      <Field
        {...shows} battle={battle} sub={sub} thought={thought} onTap={onTap} grip={grip} red={red}
        overlay={taps && ((g, c) => drawTaps(g, c, shown, battle.layout.kinds, taps.chosen, sub.current))}
      />
      {moment && <Score frame={moment.frame} title={title} />}
    </div>
  );
}
