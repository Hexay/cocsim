import type { Art } from "./art";
import { Batch, type Matrix, PLAIN, type Tint } from "./batch";

const ADD = 8;

export function compose(m: Matrix, n: Matrix): Matrix {
  const [a, b, c, d, x, y] = m as [number, number, number, number, number, number];
  const [e, f, g, h, u, v] = n as [number, number, number, number, number, number];
  return [a * e + c * f, b * e + d * f, a * g + c * h, b * g + d * h, a * u + c * v + x, b * u + d * v + y];
}

function tinted(t: Tint, color: readonly number[] | undefined, adds: boolean): Tint {
  if (!color && !adds) return t;
  const [r, g, b, a, ar, ag, ab] = (color ?? [255, 255, 255, 255, 0, 0, 0]) as [number, number, number, number, number, number, number];
  return [t[0]! * r / 255, t[1]! * g / 255, t[2]! * b / 255, t[3]! * a / 255,
    t[4]! + ar / 255, t[5]! + ag / 255, t[6]! + ab / 255, adds ? 0 : t[7]!];
}

export type Playing =
  | { type: "loop"; ms: number }
  /** stays on its last frame */
  | { type: "once"; ms: number }
  | { type: "frame"; frame: number; ms: number };

function frameOf(count: number, rate: number, playing: Playing): number {
  if (playing.type === "frame") return playing.frame % count;
  const frame = Math.max(Math.floor((playing.ms * rate) / 1000), 0);
  return playing.type === "loop" ? frame % count : Math.min(frame, count - 1);
}

type Strip = (page: number, points: readonly number[], m: Matrix, tint: Tint) => void;

/** Calls `strip` for every piece of a sprite, back to front. Clips inside it loop on their own. */
function visit(art: Art, id: number, playing: Playing, m: Matrix, tint: Tint, strip: Strip) {
  const shape = art.shapes[id];
  if (shape) {
    for (const [page, points] of shape) strip(page, points, m, tint);
    return;
  }
  const clip = art.clips[id];
  if (!clip?.frames.length) return;
  const frame = clip.frames[frameOf(clip.frames.length, clip.rate, playing)]!;
  for (let i = 0; i < frame.length; i += 3) {
    const [child, matrix, color] = [frame[i]!, frame[i + 1]!, frame[i + 2]!];
    const inner = clip.children[child];
    if (inner == null) continue;
    visit(art, inner, { type: playing.type === "once" ? "once" : "loop", ms: playing.ms },
      matrix < 0 ? m : compose(m, art.matrices[matrix]!),
      tinted(tint, color < 0 ? undefined : art.colors[color], clip.blends[child] === ADD), strip);
  }
}

export function drawSprite(batch: Batch, art: Art, id: number | null | undefined, playing: Playing, m: Matrix, tint: Tint = PLAIN) {
  if (id != null) visit(art, id, playing, m, tint, (...piece) => batch.strip(...piece));
}

/** Each icon as an image address, drawn `size` pixels wide. */
export function drawIcons(art: Art, size: number): Record<string, string> {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [size, size];
  const batch = new Batch(canvas, art.pages);
  return Object.fromEntries(Object.entries(art.cast.icons).flatMap(([name, id]) => {
    if (id == null) return [];
    const [xs, ys]: [number[], number[]] = [[], []];
    const still: Playing = { type: "frame", frame: 0, ms: 0 };
    visit(art, id, still, [1, 0, 0, 1, 0, 0], PLAIN, (_, points, m) => {
      for (let i = 0; i < points.length; i += 4) {
        xs.push(m[0]! * points[i]! + m[2]! * points[i + 1]! + m[4]!);
        ys.push(m[1]! * points[i]! + m[3]! * points[i + 1]! + m[5]!);
      }
    });
    const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
    const k = size / Math.max(right - left, bottom - top);
    batch.begin(size, size, [0.55, 0.66, 0.78]);
    drawSprite(batch, art, id, still, [k, 0, 0, k, size / 2 - (k * (left + right)) / 2, size / 2 - (k * (top + bottom)) / 2]);
    batch.flush();
    return [[name, canvas.toDataURL()]];
  }));
}
