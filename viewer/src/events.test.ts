import { expect, it } from "vitest";
import type { Frame } from "./api";
import { heard } from "./events";

const quiet: Frame = {
  sub: 0, percent: 0, stars: 0, townHall: false, timeLeft: 0, over: "", left: [], ready: [], hidden: [], traps: [],
  buildings: [[1, 50, 100, 0], [2, 50, 100, 0]], units: [[7, 40, 0, 0, 10, 10, 0, 3, 0]], spells: [], shots: [],
};

it("hears nothing when nothing happens", () => {
  expect(heard(quiet, { ...quiet, sub: 8 }, new Set())).toEqual([]);
});

it("hears arrivals, deaths, shots, ruins and stars, but not walls", () => {
  const after: Frame = {
    ...quiet, stars: 1, buildings: [[1, 0, 100, 0], [2, 0, 100, 0]], units: [[8, 41, 0, 0, 10, 10, 0, 3, 0]],
    shots: [[9, 0, 0, 60]],
  };
  expect(heard(quiet, after, new Set([2]))).toEqual(["deploy/41", "die/40", "shot/60", "destroyed", "star1"]);
  expect(heard({ ...after, buildings: quiet.buildings }, { ...after, buildings: [[1, 50, 100, 0], [2, 0, 100, 0]] }, new Set([2]))).toEqual([]);
});
