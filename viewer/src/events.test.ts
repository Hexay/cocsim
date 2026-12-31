import { expect, it } from "vitest";
import type { Frame } from "./api";
import { heard } from "./events";

const quiet: Frame = {
  sub: 0, percent: 0, stars: 0, townHall: false, timeLeft: 0, over: "", left: [], ready: [], hidden: [], invisible: [], traps: [],
  buildings: [[1, 50, 100, 0, 3], [2, 50, 100, 0, 0]], units: [[37, 40, 0, 0, 10, 10, 0, 3, 1, 5]], spells: [], shots: [], flown: [], away: [], recalled: null,
};
const buildings = new Map([[1, { data: 70, class: "Defense" }], [2, { data: 71, class: "Wall" }]] as const);

it("hears nothing when nothing happens", () => {
  expect(heard(quiet, { ...quiet, sub: 8 }, buildings)).toEqual([]);
});

it("hears arrivals, deaths, ruins and stars, but not walls", () => {
  const after: Frame = {
    ...quiet, stars: 1, buildings: [[1, 0, 100, 0, 3], [2, 0, 100, 0, 0]], units: [[8, 41, 0, 0, 10, 10, 0, 3, 0, 0]],
  };
  expect(heard(quiet, after, buildings)).toEqual(["deploy/41", "die/40", "destroyed", "star1"]);
  expect(heard(quiet, { ...quiet, buildings: [[1, 50, 100, 0, 3], [2, 0, 100, 0, 0]] }, buildings)).toEqual([]);
});

it("hears a recalled troop arrive again, not die", () => {
  const gone: Frame = { ...quiet, units: [], away: quiet.units };
  expect(heard(quiet, gone, buildings)).toEqual([]);
  expect(heard(gone, quiet, buildings)).toEqual(["deploy/40"]);
});

it("hears what attacks", () => {
  const after: Frame = { ...quiet, buildings: [[1, 50, 100, 0, 4], [2, 50, 100, 0, 0]], units: [[37, 40, 0, 0, 10, 10, 0, 3, 1, 6]] };
  expect(heard(quiet, after, buildings)).toEqual(["attack/40", "attack/70"]);
});
