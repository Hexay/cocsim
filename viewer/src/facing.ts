import type { Frame } from "./api";
import { lastAt } from "./playback";

/** Along the map's x and y. */
export type Way = readonly [dx: number, dy: number];
export interface Facing {
  /** which of three views: up, side or down */
  view: 0 | 1 | 2;
  /** degrees from up, -90, to down, 90, for sprites with more views */
  steep: number;
  /** heading left; sprites are drawn heading right */
  mirrored: boolean;
}

/** How far a side view goes up and down, in degrees. */
const SIDE = 26.6;
const REACH = [[-90, -SIDE], [-SIDE, SIDE], [SIDE, 90]] as const;
/** How much further a unit has to turn before its sprite does. */
const SLACK = 18;
/** The same for sprites with more views, which turn in smaller steps. */
const FINE_SLACK = 12;
/** Paths zigzag: a unit heads where it goes over this many frames either side. */
const AROUND = 2;
/** 1/512 tile between two frames; less is standing still. */
export const MOVED = 4;

/** The view for something heading that way. It keeps `last` until it has clearly turned away from it. */
export function facing([dx, dy]: Way, last?: Facing): Facing {
  const [across, down] = [dx - dy, dx + dy];
  const steep = (Math.atan2(down, Math.abs(across)) * 180) / Math.PI;
  const upright = 90 - Math.abs(steep) < SLACK;
  const mirrored = last && upright ? last.mirrored : across < 0;
  if (last && mirrored === last.mirrored && Math.abs(steep - last.steep) < FINE_SLACK) return last;
  if (last && steep >= REACH[last.view][0] - SLACK && steep <= REACH[last.view][1] + SLACK) return { view: last.view, steep, mirrored };
  return { view: Math.abs(steep) <= SIDE ? 1 : steep < 0 ? 0 : 2, steep, mirrored };
}

/** Which of a sprite's views, evenly spread from up to down, shows that facing. */
export function viewOf({ view, steep }: Facing, count: number): number {
  return count === 1 ? 0 : count === 3 ? view : Math.round(((steep + 90) / 180) * (count - 1));
}

/** Which way every walking unit's sprite faces, worked out as the frames arrive. */
export class Facings {
  private readonly turns = new Map<number, { sub: number; facing: Facing }[]>();
  private seen = 0;

  at(id: number, sub: number): Facing | undefined {
    const turns = this.turns.get(id) ?? [];
    return turns[lastAt(turns, sub)]?.facing;
  }

  update(frames: Frame[]) {
    const [first, end] = [Math.max(this.seen - AROUND, 0), frames.length - 1 - AROUND];
    if (this.seen >= end) return;
    const places = frames.slice(first).map((f) => new Map(f.units.map((u) => [u[0], u])));
    const way = (id: number, from: number, to: number): Way => {
      const [a, b] = [places[Math.max(from - first, 0)]!.get(id), places[to - first]!.get(id)];
      return a && b ? [b[2] - a[2], b[3] - a[3]] : [0, 0];
    };
    for (; this.seen < end; this.seen++) {
      const { sub, units } = frames[this.seen]!;
      for (const [id] of units) {
        const step = way(id, this.seen, this.seen + 1);
        if (Math.hypot(...step) <= MOVED) continue;
        const wide = way(id, this.seen - AROUND, this.seen + 1 + AROUND);
        const turns = this.turns.get(id) ?? [];
        const last = turns.at(-1)?.facing;
        const now = facing(Math.hypot(...wide) > MOVED ? wide : step, last);
        if (now !== last) this.turns.set(id, [...turns, { sub, facing: now }]);
      }
    }
  }
}
