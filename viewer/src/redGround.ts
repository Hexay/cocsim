import type { Batch } from "./batch";
import { type Camera, MAP, toScreen } from "./projection";

type Line = [number, number, number, number];
/** The ground where no troop can be put: strips of whole tiles, and the border around them. In tiles. */
export interface RedGround {
  strips: Line[];
  border: Line[];
}

/** How strongly the ground is shown, from 0 to 1. */
const [STEADY, REFUSED] = [0.6, 1];
const FLASH_MS = 700;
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

/** `refusedAt`: when a troop was last refused, on the page's clock. */
export function strengthOf(refusedAt: number): number {
  const since = (performance.now() - refusedAt) / FLASH_MS;
  return since < 1 ? REFUSED + (STEADY - REFUSED) * since : STEADY;
}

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
