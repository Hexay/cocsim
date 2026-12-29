import { describe, expect, it } from "vitest";
import type { Base, Placeable } from "./api";
import { type Things, asBattle, atLevel, clashes, fromBase, keyOf, pieceAt, toBase } from "./village";

const thing = (table: Placeable["table"], name: string, w: number, kind: Placeable["class"]): Placeable => (
  { table, name, w, h: w, data: 1, count: 2, top: 5, class: kind, range: 9, otherRange: 7, air: false, modes: true, cone: null, turn: 45,
    weapons: [{ name: "Rage", level: 1 }, { name: "Poison", level: 2 }], crafted: [], fresh: {} });
const things: Things = new Map([
  thing("buildings", "Town Hall", 4, "Town Hall"), thing("buildings", "Cannon", 3, "Defense"), thing("traps", "Bomb", 1, "Trap"),
  thing("heroes", "Barbarian King", 2, "Hero"),
].map((t) => [keyOf(t), t]));
const base: Base = {
  town_hall: 9, match_type: 5,
  buildings: [{ name: "Town Hall", level: 9, x: 20, y: 20, client: { wp_lvl: 1 } }, { name: "Cannon", level: 3, x: 24, y: 20, alt_mode: true, aim: 90, weapon: "Poison" }],
  clan_castle: [],
  traps: [{ name: "Bomb", level: 1, x: 30, y: 30 }],
  heroes: [{ hero: "Barbarian King", level: 4, x: 10, y: 10, mode: 1 }],
};

describe("a village", () => {
  it("comes back out with everything that went in", () => {
    expect(toBase(fromBase(base))).toEqual(base);
  });

  it("knows what stands on what, and off the map", () => {
    const village = fromBase(base);
    expect([...clashes(village, things)]).toEqual([]);
    village.pieces[1]!.x = 23;
    village.pieces[2]!.x = 49;
    expect([...clashes(village, things)].sort()).toEqual([1, 2, 3]);
  });

  it("finds pieces by any of their tiles", () => {
    expect(pieceAt(fromBase(base), things, 26.9, 22.9)?.name).toBe("Cannon");
    expect(pieceAt(fromBase(base), things, 27, 22)).toBeUndefined();
  });

  it("keeps defending troops as long as it has a Clan Castle", () => {
    const clan_castle = [{ unit: "Witch", level: 5, count: 2 }];
    const castle = { name: "Clan Castle", level: 5, x: 30, y: 20 };
    expect(toBase(fromBase({ ...base, clan_castle, buildings: [...base.buildings, castle] })).clan_castle).toEqual(clan_castle);
    expect(toBase(fromBase({ ...base, clan_castle })).clan_castle).toEqual([]);
  });

  it("gives a building of a lower level a spell it has", () => {
    const [, cannon] = fromBase(base).pieces;
    const lowered = (level: number) => atLevel(cannon!, things.get("buildings/Cannon")!, level).settings;
    expect([lowered(2), lowered(1)]).toEqual([{ aim: 90, weapon: "Poison" }, { aim: 90, weapon: "Rage" }]);
  });

  it("shows the crafted defense on a Crafting Station, at the level its modules add up to", () => {
    const station = { ...thing("buildings", "Crafting Station", 3, "Defense"), crafted: [{ name: "Cake Thrower", tops: [10, 10, 10], steps: [9, 18, 27] }] };
    const looks = [[4, 4, 3], [4, 4, 4], [10, 10, 10]].map((modules) => {
      const row = { name: "Crafting Station", level: 1, x: 20, y: 20, crafted: { name: "Cake Thrower", modules } };
      return asBattle(fromBase({ ...base, buildings: [row] }), new Map([[keyOf(station), station]])).layout.buildings[0]!.look;
    });
    expect(looks).toEqual(["Cake Thrower-1", "Cake Thrower-2", "Cake Thrower-4"]);
  });

  it("is drawn as a battle standing still", () => {
    const { frames, layout } = asBattle(fromBase(base), things);
    expect(layout.buildings.map((b) => [b.name, b.other, b.range])).toEqual([["Town Hall", false, 9], ["Cannon", true, 7]]);
    expect(frames[0]!.buildings.map((b) => b[3])).toEqual([0, 90]);
    expect([layout.traps.length, frames[0]!.units.length]).toEqual([1, 1]);
  });
});
