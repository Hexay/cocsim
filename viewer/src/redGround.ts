import type { Batch } from "./batch";
import { type Camera, MAP, toScreen } from "./projection";

type Line = [number, number, number, number];
/** The ground where no troop can be put: strips of whole tiles, and the border around them. In tiles. */
export interface RedGround {
  strips: Line[];
  border: Line[];
}

/** How long the ground shows after a troop is refused, and how long it then takes to fade. */
const [SHOWN_MS, FADE_MS] = [2000, 800];
const BORDER_WIDTH = 0.12;
const MOST_COVER = 0.55;

/** `closed` holds tiles as x * MAP + y. */
export function redGround(closed: readonly number[]): RedGround {
  const [tiles, strips, border] = [new Set(closed), [] as Line[], [] as Line[]];
  const has = (x: number, y: number) => x >= 0 && y >= 0 && x < MAP && y < MAP && tiles.has(x * MAP + y);
  /** Runs along one axis of the places where `test` holds. */
  const runs = (test: (along: number) => boolean, add: (from: number, to: number) => void) => {
    let from: number | undefined;
    for (let i = 0; i <= MAP; i++) {
      if (i < MAP && test(i)) from ??= i;
      else if (from !== undefined) {
        add(from, i);
        from = undefined;
      }
    }
  };
  for (let i = 0; i <= MAP; i++) {
    runs((y) => has(i, y), (from, to) => strips.push([i, from, i + 1, to]));
    runs((y) => has(i - 1, y) !== has(i, y), (from, to) => border.push([i, from, i, to]));
    runs((x) => has(x, i - 1) !== has(x, i), (from, to) => border.push([from, i, to, i]));
  }
  return { strips, border };
}

/** Whether a troop can be put at (x, y) in tiles. */
export const isOpen = (closed: readonly number[], x: number, y: number) =>
  x >= 0 && y >= 0 && x < MAP && y < MAP && !closed.includes(Math.floor(x) * MAP + Math.floor(y));

/** The grass goes on this many tiles beyond the map, and a tap may miss open ground by `SLACK`. */
const [BEYOND, SLACK, INSIDE] = [3, 0.5, 0.01];
const ontoMap = (v: number) => Math.min(Math.max(v, INSIDE), MAP - INSIDE);

/** The place on the map a tap at (x, y) in tiles means, if any. */
export function onMap(x: number, y: number): [number, number] | undefined {
  const spot: [number, number] = [ontoMap(x), ontoMap(y)];
  return Math.max(Math.abs(spot[0] - x), Math.abs(spot[1] - y)) <= BEYOND ? spot : undefined;
}

/** The open place a tap at (x, y) in tiles means, if any. */
export function openSpot(closed: readonly number[], x: number, y: number): [number, number] | undefined {
  const spot = onMap(x, y);
  if (!spot || isOpen(closed, ...spot)) return spot;
  const beside = (v: number) => [v, Math.floor(v) - INSIDE, Math.floor(v) + 1 + INSIDE];
  const far = ([a, b]: [number, number]) => Math.hypot(a - spot[0], b - spot[1]);
  return beside(spot[0]).flatMap((a) => beside(spot[1]).map((b): [number, number] => [a, b]))
    .filter((p) => far(p) <= SLACK && isOpen(closed, ...p)).sort((p, q) => far(p) - far(q))[0];
}

/** How strongly the ground is shown, from 0 to 1, so many milliseconds after a troop was refused. */
export const strengthOf = (since: number) => Math.min(Math.max(1 - (since - SHOWN_MS) / FADE_MS, 0), 1);

const corners = (c: Camera, [x0, y0, x1, y1]: Line) => [toScreen(c, x0, y0), toScreen(c, x1, y0), toScreen(c, x1, y1), toScreen(c, x0, y1)] as const;
const widened = ([x0, y0, x1, y1]: Line): Line => [x0 - BORDER_WIDTH / 2, y0 - BORDER_WIDTH / 2, x1 + BORDER_WIDTH / 2, y1 + BORDER_WIDTH / 2];

/** Under the buildings, as the game has it. */
export function layRedGround(batch: Batch, c: Camera, ground: RedGround, strength: number) {
  const lay = (line: Line, red: number, other: number, alpha: number) => {
    const [a, b, d, e] = corners(c, line);
    batch.fill([a, b, e, d], [red, other, other, alpha, 0, 0, 0, 1]);
  };
  for (const strip of ground.strips) lay(strip, 0.95, 0.03, MOST_COVER * strength);
  for (const line of ground.border) lay(widened(line), 1, 0.45, Math.min(1.6 * strength, 1));
}

/** Over plain shapes. */
export function drawRedGround(g: CanvasRenderingContext2D, c: Camera, ground: RedGround, strength: number) {
  const fill = (lines: Line[], style: string) => {
    g.fillStyle = style;
    g.beginPath();
    for (const line of lines) {
      corners(c, line).forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
      g.closePath();
    }
    g.fill();
  };
  fill(ground.strips, `rgba(242, 8, 8, ${MOST_COVER * strength})`);
  fill(ground.border.map(widened), `rgba(255, 115, 115, ${Math.min(1.6 * strength, 1)})`);
}
