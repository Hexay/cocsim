import { Batch, type Matrix, PLAIN, type Tint } from "./batch";
import type { Clip, Sprites } from "./parts";
import { drawStamp } from "./stamps";

/** The game's numbers for how a piece covers what is behind it. */
const [MULTIPLY, SCREEN, ADD] = [3, 4, 8];

// compose, tinted and visit run thousands of times a frame: taking arrays apart by pattern there makes garbage

export function compose(m: Matrix, n: Matrix): Matrix {
  const a = m[0]!, b = m[1]!, c = m[2]!, d = m[3]!;
  const e = n[0]!, f = n[1]!, g = n[2]!, h = n[3]!, u = n[4]!, v = n[5]!;
  return [a * e + c * f, b * e + d * f, a * g + c * h, b * g + d * h, a * u + c * v + m[4]!, b * u + d * v + m[5]!];
}

function tinted(t: Tint, color: readonly number[] | undefined, blend: number | undefined): Tint {
  const cover = blend === ADD ? 0 : blend === MULTIPLY ? 2 : blend === SCREEN ? 3 : t[7]!;
  if (!color) return cover === t[7] ? t : [t[0]!, t[1]!, t[2]!, t[3]!, t[4]!, t[5]!, t[6]!, cover];
  return [t[0]! * color[0]! / 255, t[1]! * color[1]! / 255, t[2]! * color[2]! / 255, t[3]! * color[3]! / 255,
    t[4]! + color[4]! / 255, t[5]! + color[5]! / 255, t[6]! + color[6]! / 255, cover];
}

export type Playing =
  | { type: "loop"; ms: number }
  /** stays on its last frame */
  | { type: "once"; ms: number }
  | { type: "frame"; frame: number; ms: number };

/** What a building is doing, for the pieces that show it. */
export interface Weapon {
  /** degrees */
  aim: number;
  awake: boolean;
  /** milliseconds since its last attack */
  fired: number | undefined;
}

const IDLE: Weapon = { aim: 0, awake: false, fired: undefined };

function stateFrame({ states, rate }: Clip, weapon: Weapon, ms: number): number | undefined {
  if (!states) return undefined;
  const { asleep, awake, fire } = states;
  const frames = (time: number) => Math.floor((Math.max(time, 0) * rate) / 1000);
  if (fire && weapon.fired !== undefined && frames(weapon.fired) < fire[1] - fire[0]) return fire[0] + frames(weapon.fired);
  const [first, end] = (weapon.awake && awake) || asleep;
  return first + (frames(ms) % (end - first));
}

/** How a clip's child plays. */
function childPlaying(clip: Clip, child: number, inner: Clip | undefined, weapon: Weapon, playing: Playing): Playing {
  const role = clip.roles?.[child];
  if (!role || !inner) return { type: playing.type === "once" ? "once" : "loop", ms: playing.ms };
  if (role === "aim") return { type: "frame", frame: weapon.aim, ms: playing.ms };
  if (role === "full") return { type: "frame", frame: inner.frames.length - 1, ms: playing.ms };
  const { fired } = weapon;
  return fired !== undefined && (fired * inner.rate) / 1000 < inner.frames.length ? { type: "once", ms: fired } : { type: "frame", frame: 0, ms: playing.ms };
}

function frameOf(count: number, rate: number, playing: Playing): number {
  if (playing.type === "frame") return playing.frame % count;
  const frame = Math.max(Math.floor((playing.ms * rate) / 1000), 0);
  return playing.type === "loop" ? frame % count : Math.min(frame, count - 1);
}

type Strip = (points: readonly number[], m: Matrix, tint: Tint) => void;

/** Calls `strip` for every piece of a sprite, back to front. Clips inside it loop on their own. */
export function visit(art: Sprites, id: number, playing: Playing, m: Matrix, tint: Tint, strip: Strip, weapon = IDLE) {
  const shape = art.shapes[id];
  if (shape) {
    for (const points of shape) strip(points, m, tint);
    return;
  }
  const clip = art.clips[id];
  if (!clip?.frames.length) return;
  const frame = clip.frames[stateFrame(clip, weapon, playing.ms) ?? frameOf(clip.frames.length, clip.rate, playing)]!;
  for (let i = 0; i < frame.length; i += 3) {
    const child = frame[i]!, matrix = frame[i + 1]!, color = frame[i + 2]!;
    const inner = clip.children[child];
    if (inner == null) continue;
    visit(art, inner, childPlaying(clip, child, art.clips[inner], weapon, playing),
      matrix < 0 ? m : compose(m, art.matrices[matrix]!),
      tinted(tint, color < 0 ? undefined : art.colors[color], clip.blends[child]), strip, weapon);
  }
}

export function drawSprite(
  batch: Batch, art: Sprites | undefined, id: number | null | undefined, playing: Playing, m: Matrix, tint: Tint = PLAIN,
  weapon?: Weapon,
) {
  if (!art || id == null || (tint === PLAIN && drawStamp(batch, art, id, playing, m, weapon))) return;
  visit(art, id, playing, m, tint, (points, at, color) => batch.strip(art, points, at, color), weapon);
}

const extents = new WeakMap<Sprites, Map<number, { x: number; y: number }>>();

/** How far a sprite reaches from its middle, at its widest. */
export function halfWidth(art: Sprites, id: number): { x: number; y: number } {
  const known = extents.get(art) ?? new Map<number, { x: number; y: number }>();
  extents.set(art, known);
  const extent = known.get(id) ?? { x: 0, y: 0 };
  for (let ms = 0; !known.has(id) && ms < 2000; ms += 125) {
    visit(art, id, { type: "loop", ms }, [1, 0, 0, 1, 0, 0], PLAIN, (points, m) => {
      for (let i = 0; i < points.length; i += 4) {
        extent.x = Math.max(extent.x, Math.abs(m[0]! * points[i]! + m[2]! * points[i + 1]! + m[4]!));
        extent.y = Math.max(extent.y, Math.abs(m[1]! * points[i]! + m[3]! * points[i + 1]! + m[5]!));
      }
    });
  }
  known.set(id, extent);
  return extent;
}

const BACKDROP = [0.302, 0.341, 0.388] as const;

/** Sprites of one part, on top of each other, fitted into a square of `size` pixels. */
export function drawPicture(batch: Batch, art: Sprites, ids: readonly (number | null | undefined)[], size: number, aim: number) {
  const still: Playing = { type: "frame", frame: aim, ms: 0 };
  const [xs, ys]: [number[], number[]] = [[], []];
  for (const id of ids) {
    if (id == null) continue;
    visit(art, id, still, [1, 0, 0, 1, 0, 0], PLAIN, (points, m) => {
      for (let i = 0; i < points.length; i += 4) {
        xs.push(m[0]! * points[i]! + m[2]! * points[i + 1]! + m[4]!);
        ys.push(m[1]! * points[i]! + m[3]! * points[i + 1]! + m[5]!);
      }
    });
  }
  const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)];
  const k = size / Math.max(right - left, bottom - top);
  batch.begin(size, size, BACKDROP, true);
  for (const id of ids) drawSprite(batch, art, id, still, [k, 0, 0, k, size / 2 - (k * (left + right)) / 2, size / 2 - (k * (top + bottom)) / 2]);
  batch.flush();
}
