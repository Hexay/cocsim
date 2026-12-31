import { expect, test } from "vitest";
import type { Frame } from "./api";
import { clockText, lastAt, momentAt } from "./playback";
import { makeCamera, toMap, toScreen } from "./projection";

const frame = (sub: number, x: number): Frame => ({
  sub, percent: 0, stars: 0, townHall: false, timeLeft: null, over: null, left: [], ready: [], hidden: [], invisible: [],
  buildings: [], traps: [], units: [[1, 4_000_008, x, 0, 10, 10, 0, 3, 0, 0]], spells: [], shots: [], flown: [], away: [], recalled: null,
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

test("units go on walking at the last frame of a battle still being played", () => {
  const heading = (frames: Frame[], sub: number) => momentAt(frames, [], sub)?.heading.map((f) => f.sub);
  const frames = [frame(100, 0), frame(108, 512), frame(116, 1024)];
  expect(heading(frames, 104)).toEqual([100, 108]);
  expect(heading(frames, 116)).toEqual([108, 116]);
  expect(heading([...frames, { ...frame(124, 1024), over: "spent" }], 124)).toEqual([124, 124]);
  expect(heading([frame(100, 0)], 100)).toEqual([100, 100]);
});

test("an arrow that flies between two frames is seen, and turrets turn the short way", () => {
  const [first, second] = [frame(100, 0), frame(108, 0)];
  first.buildings = [[7, 1, 1, 350, 0]];
  second.buildings = [[7, 1, 1, 10, 0]];
  second.flown = [[102, [[5, 0, 0, 9, 200, 0, 0, 0]]], [104, [[5, 100, 0, 9, 200, 0, 0.5, 0]]], [106, []]];
  const at = (sub: number) => momentAt([first, second], [], sub)!;
  expect([101, 102, 103, 104, 105, 107].map((sub) => at(sub).shots[0]?.x)).toEqual([undefined, 0, 50, 100, 150, undefined]);
  expect([102, 103, 104].map((sub) => at(sub).shots[0]?.flown)).toEqual([0, 0.25, 0.5]);
  expect(at(104).turning.get(7)).toBe(360);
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
