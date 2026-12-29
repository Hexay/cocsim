import { Batch, type Matrix, PLAIN, type Tint } from "./batch";
import type { Atlas } from "./atlas";
import type { Clip, Part, Sprites } from "./parts";

/** The game's numbers for how a piece covers what is behind it. A screen looks nearly the same added. */
const [MULTIPLY, SCREEN, ADD] = [3, 4, 8];

export function compose(m: Matrix, n: Matrix): Matrix {
  const [a, b, c, d, x, y] = m as [number, number, number, number, number, number];
  const [e, f, g, h, u, v] = n as [number, number, number, number, number, number];
  return [a * e + c * f, b * e + d * f, a * g + c * h, b * g + d * h, a * u + c * v + x, b * u + d * v + y];
}

function tinted(t: Tint, color: readonly number[] | undefined, blend: number | undefined): Tint {
  const cover = blend === ADD || blend === SCREEN ? 0 : blend === MULTIPLY ? 2 : t[7]!;
  if (!color && cover === t[7]) return t;
  const [r, g, b, a, ar, ag, ab] = (color ?? [255, 255, 255, 255, 0, 0, 0]) as [number, number, number, number, number, number, number];
  return [t[0]! * r / 255, t[1]! * g / 255, t[2]! * b / 255, t[3]! * a / 255,
    t[4]! + ar / 255, t[5]! + ag / 255, t[6]! + ab / 255, cover];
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
function visit(art: Sprites, id: number, playing: Playing, m: Matrix, tint: Tint, strip: Strip, weapon = IDLE) {
  const shape = art.shapes[id];
  if (shape) {
    for (const points of shape) strip(points, m, tint);
    return;
  }
  const clip = art.clips[id];
  if (!clip?.frames.length) return;
  const frame = clip.frames[stateFrame(clip, weapon, playing.ms) ?? frameOf(clip.frames.length, clip.rate, playing)]!;
  for (let i = 0; i < frame.length; i += 3) {
    const [child, matrix, color] = [frame[i]!, frame[i + 1]!, frame[i + 2]!];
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
  if (art && id != null) visit(art, id, playing, m, tint, (...piece) => batch.strip(art.page, ...piece), weapon);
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

/** Each icon as an image address, drawn `size` pixels wide. */
export function drawIcons(art: Part<"icons">, atlas: Atlas, size: number): Record<string, string> {
  const canvas = document.createElement("canvas");
  [canvas.width, canvas.height] = [size, size];
  const batch = new Batch(canvas, atlas);
  return Object.fromEntries(Object.entries(art.entry).flatMap(([name, id]) => {
    const [xs, ys]: [number[], number[]] = [[], []];
    const still: Playing = { type: "frame", frame: 0, ms: 0 };
    visit(art, id, still, [1, 0, 0, 1, 0, 0], PLAIN, (points, m) => {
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
