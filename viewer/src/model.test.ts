import { expect, it } from "vitest";
import { PAGE } from "./atlas";
import { BYTES, poseAt } from "./model";
import { readModel } from "./readModel";

const still = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0];
const lifted = [1, 0, 0, 0, 0, 1, 0, 5, 0, 0, 1, 0];

function file(): ArrayBuffer {
  const buffer = new ArrayBuffer(3 * BYTES + 5 * 48 + 3 * 2);
  const floats = new Float32Array(buffer, 0, (3 * BYTES + 5 * 48) / 4);
  floats.set([0, 0, 0, 8, 4], BYTES / 4);
  [lifted, still, still, lifted, still].forEach((frame, i) => floats.set(frame, (3 * BYTES) / 4 + 12 * i));
  new Uint16Array(buffer, 3 * BYTES + 5 * 48).set([0, 1, 2]);
  return buffer;
}

const model = readModel({
  vertices: 3, bones: 1, corners: 3, reach: 6,
  motions: { idle: { rate: 10, start: 1, scale: 2, first: 0, count: 3 }, attack: { rate: 10, start: 0, scale: 1, first: 3, count: 2 } },
}, file(), { page: 1, order: 7, x: 16, y: 32 });

it("finds the vertices, bones and corners in the file", () => {
  expect([model.across, [...model.corners]]).toEqual([3, [0, 1, 2]]);
  expect([...model.bones.slice(36, 48)]).toEqual(lifted);
});

it("loops standing from its start, and stays on an attack's last frame", () => {
  expect([0, 100, 200, 300, 400].map((ms) => poseAt(model, "idle", ms)?.row)).toEqual([1, 2, 1, 2, 1]);
  expect([0, 100, 900].map((ms) => poseAt(model, "attack", ms)?.row)).toEqual([3, 4, 4]);
  expect(poseAt(model, "die", 0)).toEqual({ row: 0, scale: 2 });
});

it("knows its image's place", () => {
  expect(model.vertices[BYTES / 4 + 3]).toBeCloseTo(24 / PAGE);
  expect(model.vertices[BYTES / 4 + 4]).toBeCloseTo(36 / PAGE);
});
