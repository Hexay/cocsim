import type { Frame } from "./api";

type Way = readonly [dx: number, dy: number];
type Row = Frame["shots"][number];
export interface Shot {
  data: number;
  x: number;
  y: number;
  /** where it is heading */
  way: Way;
  /** from its start to its aim */
  whole: Way;
  /** how much of the way is flown, from 0 to 1 */
  flown: number;
  air: boolean;
}

export const looks = ({ sub, shots, flown }: Frame) => [...flown.map(([at, rows]) => ({ sub: at, rows })), { sub, rows: shots }];

/** What flies at `sub`, after the frame at index `at`. A shot nobody saw move is left out: it has no direction yet. */
export function shotsAt(frames: Frame[], at: number, sub: number): Shot[] {
  const seen = frames.slice(at, at + 2).flatMap(looks);
  const now = Math.max(seen.findLastIndex((s) => s.sub <= sub), 0);
  const [from, to, before] = [seen[now], seen[now + 1], seen[now - 1]];
  if (!from) return [];
  const t = to ? (sub - from.sub) / (to.sub - from.sub) : 0;
  const find = (rows: Row[] | undefined, id: number) => rows?.find((r) => r[0] === id);
  return from.rows.flatMap((row) => {
    const [id, x, y, data, aimX, aimY, flown, air] = row;
    const [next, last] = [find(to?.rows, id), find(before?.rows, id)];
    // one that lands before the next look goes on as it went
    const way: Way | undefined = next ? [next[1] - x, next[2] - y] : last && [x - last[1], y - last[2]];
    if (!way) return [];
    const then = next?.[6] ?? 1;
    const left = Math.max(1 - flown, 0.001);
    return [{
      data, way, air: air === 1, x: x + way[0] * t, y: y + way[1] * t,
      whole: [(aimX - x) / left, (aimY - y) / left], flown: flown + (then - flown) * t,
    }];
  });
}
