import { expect, it } from "vitest";
import { type Corner, placeOf, wallPiece } from "./walls";

const ALL: readonly Corner[] = ["end", "turn", "tee"];
const piece = (spots: readonly (readonly [number, number])[], corners = ALL) =>
  wallPiece(new Set([[5, 5] as const, ...spots].map(([x, y]) => placeOf(x, y))), 5, 5, corners);

it("gives ends, turns and halfway joints their own piece", () => {
  expect([piece([[4, 5]]), piece([[5, 4]]), piece([[6, 5]]), piece([[5, 6]])]).toEqual([5, 6, 4, 4]);
  expect([piece([[4, 5], [5, 4]]), piece([[6, 5], [5, 6]]), piece([[4, 5], [5, 6]])]).toEqual([7, 4, 5]);
  expect(piece([[4, 5], [6, 5], [5, 6]])).toBe(5);
});

it("keeps the plain piece in a line, at a crossing and alone", () => {
  expect([piece([[4, 5], [6, 5]]), piece([[5, 4], [5, 6]]), piece([[4, 5], [6, 5], [5, 4], [5, 6]]), piece([])]).toEqual([1, 2, 3, 0]);
});

it("uses only the corners a level has", () => {
  expect(piece([[4, 5], [6, 5], [5, 6]], ["end", "turn"])).toBe(1);
  expect(piece([[4, 5]], [])).toBe(1);
});
