import type { Layout } from "./api";
import type { Art } from "./art";
import type { Batch, Matrix, Tint } from "./batch";
import type { History } from "./history";
import { type Moment, SUB_MS } from "./playback";
import { type Camera, scaleOf, toScreen } from "./projection";
import type { RedGround } from "./redGround";
import { type Playing, drawSprite } from "./sprite";

/** The art's units per half tile across: the squares of the ground's grass are tiles. */
const ART_TILE = 28;
/** How far up the screen, in half tiles across, one tile of the tables' heights goes. Matched by eye to the floors of towers. */
export const RISE = 1.5;

export interface Scene {
  art: Art;
  layout: Layout;
  history: History;
  hiddenThings: boolean;
  /** ids of everything that flies */
  flying: ReadonlySet<number>;
  /** the ground no troop can be put on, when it is shown */
  red: { ground: RedGround; strength: number } | null;
}

/** What every part of the scene is drawn with. */
export interface Brush {
  batch: Batch;
  camera: Camera;
  scene: Scene;
  moment: Moment;
  /** milliseconds into the battle */
  ms: number;
  /** screen pixels per unit of the art */
  size: number;
  /** where something of the art goes that stands at (x, y) in tiles */
  at: (x: number, y: number, up?: number, scale?: number, mirrored?: boolean) => Matrix;
  /** milliseconds since a sub-step */
  since: (sub: number) => number;
  effect: (name: string, playing: Playing, m: Matrix, tint?: Tint) => void;
}

export function makeBrush(batch: Batch, camera: Camera, scene: Scene, moment: Moment): Brush {
  const size = scaleOf(camera) / ART_TILE;
  const effects = scene.art.part("effects", "effects");
  return {
    batch, camera, scene, moment, size,
    ms: moment.sub * SUB_MS,
    at: (x, y, up = 0, scale = 1, mirrored = false) => {
      const [px, py] = toScreen(camera, x, y, up);
      return [(mirrored ? -size : size) * scale, 0, 0, size * scale, px, py];
    },
    since: (sub) => (moment.sub - sub) * SUB_MS,
    effect: (name, playing, m, tint) => drawSprite(batch, effects, effects?.entry.named[name], playing, m, tint),
  };
}
