import { describe, expect, it } from "vitest";
import type { Frame } from "./api";
import { History } from "./history";
import { compose } from "./sprite";

const frame = (sub: number, hitpoints: number, units: Frame["units"]): Frame => ({
  sub, percent: 0, stars: 0, townHall: false, timeLeft: 0, over: "", left: [], ready: [], hidden: [], invisible: [], traps: [],
  buildings: [[1, hitpoints, 100, 0, sub >= 8 ? 1 : 0]], units, spells: [], shots: [], flown: [], away: [], recalled: null,
});
const unit: Frame["units"][number] = [7, 1, 0, 0, 10, 10, 0, 3, 0, 0];

describe("History", () => {
  it("notes once when a building falls and a unit is gone", () => {
    const history = new History();
    const frames = [frame(0, 100, [unit]), frame(8, 0, [unit])];
    history.update(frames);
    frames.push({ ...frame(16, 0, []), traps: [5] });
    history.update(frames);
    history.update(frames);
    expect([...history.ruined]).toEqual([[1, 8]]);
    expect([4, 8, 10].map((sub) => history.sinceAttack(1, sub))).toEqual([undefined, 0, 32]);
    expect([...history.sprung]).toEqual([[5, 16]]);
    expect(history.fallen).toEqual([{ sub: 16, unit }]);
    expect([...history.died]).toEqual([[7, 16]]);
  });
});

it("does not take a recalled unit for a fallen one", () => {
  const history = new History();
  history.update([frame(0, 100, [unit]), { ...frame(8, 100, []), away: [unit] }, frame(16, 100, [unit])]);
  expect(history.fallen).toEqual([]);
});

describe("what lands", () => {
  it("notes where a shot was aimed once it is gone, and each attack of a unit", () => {
    const history = new History();
    const shot: Frame["shots"][number] = [5, 10, 0, 9, 300, 40, 0.1, 1];
    const hitting = (attacks: number): Frame["units"][number] => [7, 1, 0, 0, 10, 10, 0, 3, 1, attacks];
    history.update([{ ...frame(0, 100, [hitting(0)]), shots: [shot] }, { ...frame(8, 90, [hitting(1)]), flown: [[2, [shot]], [4, []]] }, frame(16, 90, [hitting(1)])]);
    expect(history.landed).toEqual([{ sub: 4, x: 300, y: 40, air: true }]);
    expect(history.blows.map((b) => b.sub)).toEqual([8]);
  });
});

describe("compose", () => {
  it("applies the inner matrix first", () => {
    expect(compose([2, 0, 0, 2, 10, 0], [1, 0, 0, 1, 3, 4])).toEqual([2, 0, 0, 2, 16, 8]);
  });
});
