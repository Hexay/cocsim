import { expect, it } from "vitest";
import { makeCamera, pinch, toMap } from "./projection";

const LIMITS = [0.5, 6] as const;

it("keeps the ground under both fingers as they part and move", () => {
  const c = makeCamera(400, 800, "isometric");
  const [from, to] = [[{ x: 150, y: 300 }, { x: 250, y: 300 }], [{ x: 120, y: 340 }, { x: 320, y: 340 }]] as const;
  const under = from.map(({ x, y }) => toMap(c, x, y));
  pinch(c, from, to, LIMITS);
  expect(c.zoom).toBeCloseTo(2);
  to.forEach(({ x, y }, i) => toMap(c, x, y).forEach((v, k) => expect(v).toBeCloseTo(under[i]![k]!)));
});

it("stops at the closest and farthest zoom", () => {
  const c = makeCamera(400, 800, "isometric");
  const [near, wide] = [[{ x: 190, y: 300 }, { x: 210, y: 300 }], [{ x: 0, y: 300 }, { x: 400, y: 300 }]] as const;
  pinch(c, near, wide, LIMITS);
  expect(c.zoom).toBe(6);
  pinch(c, wide, near, LIMITS);
  pinch(c, wide, near, LIMITS);
  expect(c.zoom).toBe(0.5);
});
