import { expect, test } from "vitest";
import { AIR, GROUND, heightOf } from "./flight";

const shot = { whole: [2048, 0], air: false } as const;

test("a shot starts at its weapon, arcs as high as the tables say and ends at its target", () => {
  expect(heightOf(shot, 3, 5, 0)).toBe(3);
  expect(heightOf(shot, 3, 5, 1)).toBeCloseTo(GROUND);
  expect(heightOf(shot, GROUND, 5, 0.5)).toBeCloseTo(GROUND + 5);
  expect(heightOf(shot, GROUND, 0, 0.5)).toBeCloseTo(GROUND + 1);
  expect(heightOf(shot, GROUND, null, 0.5)).toBeCloseTo(GROUND);
  expect(heightOf({ ...shot, air: true }, 3, null, 1)).toBeCloseTo(AIR);
});
