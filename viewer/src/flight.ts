import type { Shot } from "./shots";
import { TILE } from "./playback";

/** Tiles up something in the air is hit, and something on the ground. */
export const [AIR, GROUND] = [2.6, 0.8];
/** Tiles a shot rises per tile it flies where the tables only say that it does. By eye. */
const RISES = 0.25;

/** How high a shot is, in tiles, when `flown` of its way is behind it. `from`: where it starts; `arc`: Entries["shot"]. */
export function heightOf({ whole, air }: Pick<Shot, "whole" | "air">, from: number, arc: number | null | undefined, flown: number): number {
  const to = air ? AIR : GROUND;
  const peak = arc == null ? 0 : arc || (Math.hypot(...whole) / TILE) * RISES;
  return from + (to - from) * flown + 4 * peak * flown * (1 - flown);
}
