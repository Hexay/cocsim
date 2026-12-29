import { expect, test } from "vitest";
import type { Frame } from "./api";
import { clockText, lastAt, momentAt } from "./playback";
import { makeCamera, toMap, toScreen } from "./projection";

const frame = (sub: number, x: number): Frame => ({
  sub, percent: 0, stars: 0, townHall: false, timeLeft: null, over: null, left: [], ready: [], hidden: [],
  buildings: [], traps: [], units: [[1, 4_000_008, x, 0, 10, 10, 0, 3, 0, 0]], spells: [], shots: [],
});

test("finds the last frame at or before a moment", () => {
  const frames = [frame(100, 0), frame(108, 0), frame(116, 0)];
  expect([99, 100, 107, 108, 500].map((s) => lastAt(frames, s))).toEqual([-1, 0, 0, 1, 2]);
});

test("units move between frames and stop at the last", () => {
  const frames = [frame(100, 0), frame(108, 512)];
  expect(momentAt(frames, [], 104)?.units[0]?.[2]).toBe(256);
  expect(momentAt(frames, [], 999)?.units[0]?.[2]).toBe(512);
  expect(momentAt([], [], 0)).toBeUndefined();
});

test("a click lands on the tile that was drawn there", () => {
  for (const view of ["isometric", "top"] as const) {
    const camera = { ...makeCamera(900, 600, view), zoom: 1.7, panX: 40, panY: -25 };
    const [x, y] = toMap(camera, ...toScreen(camera, 12.25, 40.5));
    expect(x).toBeCloseTo(12.25);
    expect(y).toBeCloseTo(40.5);
  }
});

test("clock", () => {
  expect(clockText(0)).toBe("0:00");
  expect(clockText(11_250)).toBe("3:00");
});
