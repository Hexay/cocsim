import { describe, expect, it } from "vitest";
import type { Frame } from "./api";
import { healthOf } from "./ArmyBar";

const unit = (data: number, left: number, team: number): Frame["units"][number] => [data + team, data, 0, 0, left, 200, team, 0, 0, 0];

describe("a hero's health on its card", () => {
  it("is the attacking one's, and nothing once it fell", () => {
    const units = [unit(7, 200, 1), unit(7, 50, 0), unit(8, 0, 0)];
    expect([7, 8, 9].map((hero) => healthOf({ units, away: [] }, hero))).toEqual([0.25, 0, 0]);
  });
  it("stays while a Recall has it off the map", () => {
    expect(healthOf({ units: [], away: [unit(7, 50, 0)] }, 7)).toBe(0.25);
  });
});
