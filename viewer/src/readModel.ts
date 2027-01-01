import { type Located, PAGE } from "./atlas";
import { BYTES, type Model } from "./model";
import type { File } from "./parts";

const FLOAT = 4;
/** floats of a bone's 3 x 4 matrix */
const MATRIX = 12;
/** where a vertex has its place in the image, in floats */
const [U, V] = [3, 4];

/** A model's file (python/cocsim/art/model_file.py) as the graphics card takes it. `place`: where its image is. */
export function readModel(about: NonNullable<File["model"]>, file: ArrayBuffer, { page, order, x, y }: Located): Model {
  const { reach, motions } = about;
  const rows = Object.values(motions).reduce((sum, motion) => sum + motion.count, 0);
  const vertices = new Float32Array(file, 0, (about.vertices * BYTES) / FLOAT);
  const bones = new Float32Array(file, vertices.byteLength, rows * about.bones * MATRIX);
  const corners = new Uint16Array(file, vertices.byteLength + bones.byteLength, about.corners);
  for (let at = 0; at < vertices.length; at += BYTES / FLOAT) {
    vertices[at + U] = (vertices[at + U]! + x) / PAGE;
    vertices[at + V] = (vertices[at + V]! + y) / PAGE;
  }
  return { page, order, vertices, corners, bones, across: (about.bones * MATRIX) / 4, motions, reach };
}
