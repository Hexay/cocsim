import { type Located, PAGE } from "./atlas";
import { BYTES, type Model } from "./model";
import type { File } from "./parts";

type Raw = NonNullable<File["model"]>;

/** Of a model's vertices and frames, the ones its reach is told from, and what is added to be sure. */
const [EVERY_VERTEX, EVERY_FRAME, SPARE] = [23, 5, 1.3];

function reachOf({ points, joints, weights }: Raw, rows: readonly (readonly number[])[]): number {
  let most = 0;
  for (let f = 0; f < rows.length; f += EVERY_FRAME) {
    const bones = rows[f]!;
    for (let v = 0; v < points.length / 3; v += EVERY_VERTEX) {
      const out: [number, number, number] = [0, 0, 0];
      for (let k = 4 * v; k < 4 * v + 4; k++) {
        for (const axis of [0, 1, 2] as const) {
          const at = 12 * joints[k]! + 4 * axis;
          out[axis] += weights[k]! * (bones[at]! * points[3 * v]! + bones[at + 1]! * points[3 * v + 1]! + bones[at + 2]! * points[3 * v + 2]! + bones[at + 3]!);
        }
      }
      most = Math.max(most, Math.hypot(...out));
    }
  }
  return most * SPARE || 1;
}

/** A model of the files as the graphics card takes it. `place`: where its image is. */
export function packModel(raw: Raw, { page, order, x, y }: Located): Model {
  const count = raw.points.length / 3;
  const vertices = new ArrayBuffer(count * BYTES);
  const view = new DataView(vertices);
  for (let v = 0; v < count; v++) {
    const at = v * BYTES;
    for (let k = 0; k < 3; k++) view.setFloat32(at + 4 * k, raw.points[3 * v + k]!, true);
    view.setFloat32(at + 12, (raw.uvs[2 * v]! + x) / PAGE, true);
    view.setFloat32(at + 16, (raw.uvs[2 * v + 1]! + y) / PAGE, true);
    for (let k = 0; k < 4; k++) {
      view.setUint8(at + 20 + k, raw.joints[4 * v + k]!);
      view.setUint16(at + 24 + 2 * k, Math.round(raw.weights[4 * v + k]! * 65_535), true);
    }
  }
  const motions: Model["motions"] = {};
  const rows: (readonly number[])[] = [];
  for (const [name, { rate, start, scale, frames }] of Object.entries(raw.motions)) {
    motions[name] = { rate, start, scale, first: rows.length, count: frames.length };
    rows.push(...frames);
  }
  const wide = rows[0]?.length ?? 0;
  const bones = new Float32Array(wide * rows.length);
  rows.forEach((row, i) => bones.set(row, i * wide));
  return { page, order, vertices, corners: Uint16Array.from(raw.corners), bones, across: wide / 4, motions, reach: reachOf(raw, rows) };
}
