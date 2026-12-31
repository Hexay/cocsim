import { expect, it } from "vitest";
import { PAGE } from "./atlas";
import { BYTES, poseAt } from "./model";
import { packModel } from "./packModel";

const still = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
const lifted = [1, 0, 0, 0, 0, 1, 0, 5, 0, 0, 1, 0];
const model = packModel({
  points: [0, 0, 0, 3, 0, 0, 0, 4, 0], uvs: [0, 0, 8, 0, 0, 8], joints: Array<number>(12).fill(0), weights: [1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0], corners: [0, 1, 2],
  motions: { idle: { rate: 10, start: 1, scale: 2, frames: [lifted, still, still] }, attack: { rate: 10, start: 0, scale: 1, frames: [lifted, still] } },
}, { page: 1, order: 7, x: 16, y: 32 });

it("puts all motions' frames below each other", () => {
  expect([model.across, model.bones.length]).toEqual([3, 5 * 12]);
  expect(model.motions.attack).toMatchObject({ first: 3, count: 2 });
});

it("loops standing from its start, and stays on an attack's last frame", () => {
  expect([0, 100, 200, 300, 400].map((ms) => poseAt(model, "idle", ms)?.row)).toEqual([1, 2, 1, 2, 1]);
  expect([0, 100, 900].map((ms) => poseAt(model, "attack", ms)?.row)).toEqual([3, 4, 4]);
  expect(poseAt(model, "die", 0)).toEqual({ row: 0, scale: 2 });
});

it("knows its image's place and how far it reaches", () => {
  const view = new DataView(model.vertices);
  expect(view.getFloat32(BYTES + 12, true)).toBeCloseTo(24 / PAGE);
  expect(view.getUint16(24, true)).toBe(65_535);
  expect(model.reach).toBeGreaterThanOrEqual(5);
});
