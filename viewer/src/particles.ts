import type { Brush } from "./brush";
import { toScreen } from "./projection";

const FLASH_MS = 250;
const DEBRIS_MS = 800;
const SMOKE_MS = 1000;
export const COLLAPSE_MS = 1100;
/** Sorts of debris python/cocsim/art/effects.py names. */
const SORTS = 8;

/** Always the same number from 0 to 1 for a seed, so that a moment looks the same whenever it is shown. */
export function random(seed: number): number {
  const n = Math.sin(seed * 12.9898) * 43758.5453;
  return n - Math.floor(n);
}

/** A building `wide` tiles across that fell `age` milliseconds ago: a flash, smoke and flying debris. */
export function drawCollapse(brush: Brush, [x, y]: readonly [number, number], wide: number, seed: number, age: number) {
  const { at, effect } = brush;
  drawBlast(brush, [x, y], wide, seed, age);
  const t = age / DEBRIS_MS;
  for (let i = 0; t < 1 && i < wide * 3; i++) {
    const [turn, far] = [random(seed + i + 100) * 2 * Math.PI, (0.4 + random(seed + i + 150)) * wide * 0.8 * t];
    const height = (1.5 + 2 * random(seed + i + 200)) * 4 * t * (1 - t);
    effect(`debris${(i % SORTS) + 1}`, { type: "loop", ms: 0 }, at(x + Math.cos(turn) * far, y + Math.sin(turn) * far, height));
  }
}

/** A flash and smoke `wide` tiles across. */
export function drawBlast({ at, effect }: Brush, [x, y]: readonly [number, number], wide: number, seed: number, age: number) {
  if (age < FLASH_MS) {
    effect("fire", { type: "once", ms: age * 3 }, at(x, y, 0.5, wide * 0.8), [1.2, 1.2, 1.2, 1 - age / FLASH_MS, 0, 0, 0, 1]);
  }
  for (let i = 0; i < wide * 3; i++) {
    const [turn, far] = [random(seed + i) * 2 * Math.PI, random(seed + i + 50) * wide * 0.5];
    const t = age / SMOKE_MS;
    if (t < 1) {
      effect("smoke", { type: "once", ms: age }, at(x + Math.cos(turn) * far * (1 + t), y + Math.sin(turn) * far * (1 + t), t * 1.5, 1 + t),
        [1.5, 1.4, 1.3, 0.7 * (1 - t), 0, 0, 0, 1]);
    }
  }
}

/** Fire from a dragon `up` tiles high at (x, y) to what it burns. */
export function drawBreath({ camera, effect, ms, size }: Brush, [x, y, up]: readonly [number, number, number], foe: readonly [number, number]) {
  const [px, py] = toScreen(camera, x, y, up);
  const [qx, qy] = toScreen(camera, foe[0], foe[1], 0.8);
  for (let i = 0; i < 9; i++) {
    const t = (ms / 500 + i / 9) % 1;
    const k = size * (0.4 + t);
    effect("fire", { type: "once", ms: t * 1200 }, [k, 0, 0, k, px + (qx - px) * t, py + (qy - py) * t], [1, 1, 1, 1 - t * 0.5, 0, 0, 0, 1]);
  }
}
