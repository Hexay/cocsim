import type { Batch, Tint } from "./batch";
import type { Model } from "./parts";

type Motion = Model["motions"][string];

const BUCKETS = 512;
/** Height and depth on screen for a camera that shows a tile three quarters as high as wide. */
const [FLAT, STEEP] = [0.75, 0.66];

/** The model's vertices in a frame of a motion: x, y (up) and z of each. */
function pose(model: Model, bones: readonly number[]): Float32Array {
  const { points, joints, weights } = model;
  const out = new Float32Array(points.length);
  for (let v = 0; v < points.length / 3; v++) {
    const [x, y, z] = [points[3 * v]!, points[3 * v + 1]!, points[3 * v + 2]!];
    for (let k = 4 * v; k < 4 * v + 4; k++) {
      const weight = weights[k]!;
      if (!weight) continue;
      const m = 12 * joints[k]!;
      for (let row = 0; row < 3; row++) {
        const at = m + 4 * row;
        out[3 * v + row]! += weight * (bones[at]! * x + bones[at + 1]! * y + bones[at + 2]! * z + bones[at + 3]!);
      }
    }
  }
  return out;
}

function frameAt(motion: Motion, ms: number, loops: boolean): number {
  const frame = Math.floor((Math.max(ms, 0) * motion.rate) / 1000);
  if (!loops) return Math.min(frame, motion.frames.length - 1);
  return motion.start + (frame % (motion.frames.length - motion.start));
}

/** Draws a model standing at (px, py), turned `yaw` radians from facing the viewer towards the right. */
export function drawModel(batch: Batch, model: Model, action: string, ms: number, yaw: number, px: number, py: number, scale: number, tint: Tint) {
  const motion = model.motions[action] ?? model.motions.idle;
  if (!motion) return;
  const size = scale * motion.scale;
  const posed = pose(model, motion.frames[frameAt(motion, ms, action === "walk" || action === "idle")]!);
  const [cos, sin] = [Math.cos(yaw) * size, Math.sin(yaw) * size];
  const count = posed.length / 3;
  const places = new Float32Array(4 * count);
  const depths = new Float32Array(count);
  for (let v = 0; v < count; v++) {
    const [x, y, z] = [posed[3 * v]!, posed[3 * v + 1]!, posed[3 * v + 2]!];
    const near = z * cos - x * sin;
    places[4 * v] = px + x * cos + z * sin;
    places[4 * v + 1] = py - y * size * STEEP + near * FLAT;
    places[4 * v + 2] = model.uvs[2 * v]!;
    places[4 * v + 3] = model.uvs[2 * v + 1]!;
    depths[v] = near * STEEP + y * size * FLAT;
  }
  batch.triangles(model.page, places, farthestFirst(model.corners, places, depths), tint);
}

/** The triangles that face the viewer, ordered by depth into buckets: enough at this size, and linear. */
function farthestFirst(corners: readonly number[], places: Float32Array, depths: Float32Array): number[] {
  let [least, most] = [Infinity, -Infinity];
  for (const d of depths) [least, most] = [Math.min(least, d), Math.max(most, d)];
  const buckets: number[][] = Array.from({ length: BUCKETS }, () => []);
  for (let i = 0; i < corners.length; i += 3) {
    const [a, b, c] = [corners[i]!, corners[i + 1]!, corners[i + 2]!];
    const [ax, ay] = [places[4 * a]!, places[4 * a + 1]!];
    const turn = (places[4 * b]! - ax) * (places[4 * c + 1]! - ay) - (places[4 * c]! - ax) * (places[4 * b + 1]! - ay);
    if (turn >= 0) continue;
    const depth = (depths[a]! + depths[b]! + depths[c]!) / 3;
    buckets[Math.min(Math.floor(((depth - least) / (most - least || 1)) * BUCKETS), BUCKETS - 1)]!.push(a, b, c);
  }
  return buckets.flat();
}
