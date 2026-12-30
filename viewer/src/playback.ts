import type { Decision, Frame } from "./api";
import { type Shot, shotsAt } from "./shots";

export const SUB_MS = 16;
export const TILE = 512;

/** The index of the last item at or before `sub`, -1 when none is. */
export function lastAt(items: { sub: number }[], sub: number): number {
  let [low, high] = [0, items.length];
  while (low < high) {
    const middle = (low + high) >> 1;
    if (items[middle]!.sub <= sub) low = middle + 1;
    else high = middle;
  }
  return low - 1;
}

export interface Moment {
  sub: number;
  frame: Frame;
  /** The two frames that tell where things are heading. At the last frame of a battle still being played they are the ones
   * before it: a live battle is often shown right up to there, and nothing has stopped. */
  heading: readonly [Frame, Frame];
  units: Frame["units"];
  shots: Shot[];
  /** building id -> where its weapon points, in degrees, while that changes */
  turning: ReadonlyMap<number, number>;
  decision: Decision | undefined;
}

/** The battle at `sub`, with units and shots between their places in the frames either side. */
export function momentAt(frames: Frame[], decisions: Decision[], sub: number): Moment | undefined {
  const at = Math.max(lastAt(frames, sub), 0);
  const [frame, next] = [frames[at], frames[at + 1]];
  if (!frame) return undefined;
  const decision = decisions[lastAt(decisions, sub)];
  const before = frame.over === null ? (frames[at - 1] ?? frame) : frame;
  const shots = shotsAt(frames, at, sub);
  if (!next) return { sub, frame, heading: [before, frame], units: frame.units, shots, turning: new Map(), decision };
  const t = Math.min(Math.max((sub - frame.sub) / (next.sub - frame.sub), 0), 1);
  const between = (a: number, b: number) => a + (b - a) * t;
  const units = new Map(next.units.map((u) => [u[0], u]));
  const aims = new Map(next.buildings.map((b) => [b[0], b[3]]));
  return {
    sub,
    frame,
    heading: [frame, next],
    units: frame.units.map((u) => {
      const to = units.get(u[0]) ?? u;
      return [u[0], u[1], between(u[2], to[2]), between(u[3], to[3]), u[4], u[5], u[6], u[7], u[8], u[9]];
    }),
    shots,
    turning: new Map(frame.buildings.flatMap(([id, , , aim]) => {
      const turn = (((aims.get(id) ?? aim) - aim + 540) % 360) - 180;
      return turn ? [[id, aim + turn * t] as const] : [];
    })),
    decision,
  };
}

export function clockText(sub: number): string {
  const seconds = Math.max(Math.round((sub * SUB_MS) / 1000), 0);
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}
