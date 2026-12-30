import { expect, it } from "vitest";
import { tapAt } from "./tapMarks";
import { type Battle, reach } from "./useGame";

it("finds the nearest tap, and none that is far", () => {
  const taps = [[10, 10], [11, 10], null].map((at) => ({ sub: 0, kind: 1, refused: null, where: at && ([at[0]! * 512, at[1]! * 512] as [number, number]) }));
  expect([tapAt(taps, 10.9, 10), tapAt(taps, 9.8, 10), tapAt(taps, 20, 10)]).toEqual([1, 0, undefined]);
});

it("shows two battles only as far as both are played", () => {
  const battle = (first: number, last: number, over: string | null) => ({ frames: [{ sub: first }, { sub: last }], over }) as Battle;
  expect(reach(battle(100, 900, null), battle(0, 500, null))).toBe(600);
  expect(reach(battle(100, 900, "time"), battle(0, 500, null))).toBe(600);
  expect(reach(battle(100, 900, "time"), battle(0, 1500, "time"))).toBe(1600);
});
