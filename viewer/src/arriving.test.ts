import { describe, expect, it } from "vitest";
import type { Layout } from "./api";
import { asUnits, stillArriving } from "./arriving";

const at = (key: number, kind: number, sub: number | null) => ({ key, kind, x: 512, y: 1024, sub });

describe("what was placed and is not in the battle on screen yet", () => {
  it("shows until a later frame than the one it was placed at", () => {
    const all = [at(1, 1, null), at(2, 1, 16), at(3, 1, 24)];
    expect(stillArriving(all, 16).map((a) => a.key)).toEqual([1, 2, 3]);
    expect(stillArriving(all, 24).map((a) => a.key)).toEqual([1, 3]);
    expect(stillArriving(all, 32).map((a) => a.key)).toEqual([1]);
  });

  it("stands as a unit of its level, unless it is a spell", () => {
    const card = { label: "", table: "", name: "", castle: false };
    const kinds = [{ ...card, method: "deploy", id: 7, level: 5 }, { ...card, method: "spell", id: 8, level: 1 }];
    const units = asUnits({ kinds } as unknown as Layout, [at(1, 0, null), at(2, 1, null)]);
    expect(units.map((u) => [u[1], u[2], u[3], u[7]])).toEqual([[7, 512, 1024, 4]]);
  });
});
