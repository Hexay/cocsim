import { describe, expect, it } from "vitest";
import { MAP } from "./projection";
import { redGround, strengthOf } from "./redGround";

const tile = (x: number, y: number) => x * MAP + y;

describe("the ground no troop can be put on", () => {
  it("covers every tile once, with a border only around the outside", () => {
    const { strips, border } = redGround([tile(4, 4), tile(4, 5), tile(5, 4), tile(5, 5)]);
    expect(strips).toEqual([[4, 4, 5, 6], [5, 4, 6, 6]]);
    expect(border).toHaveLength(4);
    expect(border).toEqual(expect.arrayContaining([[4, 4, 4, 6], [6, 4, 6, 6], [4, 4, 6, 4], [4, 6, 6, 6]]));
  });

  it("shows only for a few seconds after a troop was refused", () => {
    expect([0, 1900, 2400, 2800, 9000, Infinity].map(strengthOf)).toEqual([1, 1, 0.5, 0, 0, 0]);
  });

  it("reaches the map's edges, and leaves holes open", () => {
    const { strips, border } = redGround([tile(0, 0), tile(0, 2), tile(MAP - 1, MAP - 1)]);
    expect(strips).toEqual([[0, 0, 1, 1], [0, 2, 1, 3], [MAP - 1, MAP - 1, MAP, MAP]]);
    expect(border).toHaveLength(12);
  });
});
