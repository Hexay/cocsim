import type { Located } from "./atlas";

interface Motion {
  rate: number;
  /** the frame it goes on from once it was played */
  start: number;
  scale: number;
  /** its first row of bones */
  first: number;
  count: number;
}

/** Bytes per vertex: x, y (up) and z, u and v, four bones and four weights. */
export const BYTES = 32;

/** A 3D model as the graphics card takes it. */
export interface Model extends Pick<Located, "page" | "order"> {
  vertices: ArrayBuffer;
  /** three vertices per triangle */
  corners: Uint16Array;
  /** a row per frame of all motions, with three times four numbers per bone */
  bones: Float32Array;
  /** fours of numbers in a row */
  across: number;
  motions: Record<string, Motion>;
  /** no pose goes further from the middle */
  reach: number;
}

/** The row of bones and the scale for a moment of an action. */
export function poseAt(model: Pick<Model, "motions">, action: string, ms: number): { row: number; scale: number } | undefined {
  const motion = model.motions[action] ?? model.motions.idle;
  if (!motion) return undefined;
  const { rate, start, scale, first, count } = motion;
  const frame = Math.floor((Math.max(ms, 0) * rate) / 1000);
  const loops = action === "walk" || action === "idle";
  return { row: first + (loops ? start + (frame % (count - start)) : Math.min(frame, count - 1)), scale };
}
