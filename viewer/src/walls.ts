import { MAP } from "./projection";

/** Where the game's tables give a wall another piece: where a line ends, turns, or meets another halfway. */
export type Corner = "end" | "turn" | "tee";

/** The place of a wall in the numbers `wallPiece` takes. */
export const placeOf = (x: number, y: number) => x * MAP + y;

function cornerOf(before: number, after: number, left: number, right: number): Corner | undefined {
  const count = before + after + left + right;
  if (count === 1) return "end";
  if (count === 2 && before !== after) return "turn";
  return count === 3 ? "tee" : undefined;
}

/** Which of its sprites a wall shows, among those of WALL_PIECES in python/cocsim/art/catalogue.py. `walls`: the places of those that stand. */
export function wallPiece(walls: ReadonlySet<number>, x: number, y: number, corners: readonly Corner[]): number {
  const at = (dx: number, dy: number) => Number(walls.has(placeOf(x + dx, y + dy)));
  const [before, left] = [at(-1, 0), at(0, -1)];
  const corner = cornerOf(before, at(1, 0), left, at(0, 1));
  return before + 2 * left + (corner && corners.includes(corner) ? 4 : 0);
}
