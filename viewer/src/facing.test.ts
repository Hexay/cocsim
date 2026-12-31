import { expect, test } from "vitest";
import type { Frame } from "./api";
import { Facings, facing, viewOf } from "./facing";

const walk = (steps: [number, number][]): Frame[] => {
  let [x, y] = [0, 0];
  return steps.map(([dx, dy], i) => {
    [x, y] = [x + dx, y + dy];
    return {
      sub: i * 8, percent: 0, stars: 0, townHall: false, timeLeft: null, over: null, left: [], ready: [], hidden: [], invisible: [], buildings: [],
      traps: [], units: [[1, 4_000_004, x, y, 10, 10, 0, 0, 0, 0]], spells: [], shots: [], flown: [], away: [], recalled: null,
    };
  });
};
const views = (frames: Frame[]) => {
  const facings = new Facings();
  for (let n = 1; n <= frames.length; n += 3) facings.update(frames.slice(0, n));
  facings.update(frames);
  return frames.map((f) => facings.at(1, f.sub)?.view);
};

test("faces where it is heading", () => {
  expect(facing([1, 1])).toEqual({ view: 2, steep: 90, mirrored: false });
  expect(facing([-1, -1]).view).toBe(0);
  expect(facing([1, -1])).toEqual({ view: 1, steep: 0, mirrored: false });
  expect(facing([-1, 1])).toEqual({ view: 1, steep: 0, mirrored: true });
});

test("siege machines have nine views from up to down, some things one", () => {
  const ways: [number, number][] = [[-1, -1], [0, -1], [1, -1], [1, 0], [1, 1], [0, 1], [-1, 1], [-1, 0]];
  expect(ways.map((way) => viewOf(facing(way), 9))).toEqual([0, 2, 4, 6, 8, 6, 4, 2]);
  expect(ways.map((way) => facing(way).mirrored)).toEqual([false, false, false, false, false, true, true, true]);
  expect(viewOf(facing([1, 1]), 3)).toBe(2);
  expect(viewOf(facing([1, 1]), 1)).toBe(0);
});

test("a zigzag path does not turn a sprite at every step, a corner does", () => {
  const zigzag = Array.from({ length: 24 }, (_, i): [number, number] => (i % 4 < 2 ? [90, 0] : [70, -70]));
  expect(new Set(zigzag.map((way) => facing(way).view)).size).toBe(2);
  expect(new Set(views(walk(zigzag))).size).toBe(1);
  const corner = Array.from({ length: 24 }, (_, i): [number, number] => (i < 12 ? [70, 70] : [70, -70]));
  expect(new Set(views(walk(corner)))).toEqual(new Set([2, 1]));
});
