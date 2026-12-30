import type { Building, Frame } from "./api";
import type { Brush } from "./brush";
import { AIR, GROUND } from "./flight";
import { TILE, lastAt } from "./playback";

const HIT_MS = 660;
const HIT_SUBS = HIT_MS / 16;
/** Tiles from its target within which a unit hits it by hand; what others shoot hits when it lands. */
const ARM = 1.6;

const clamp = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high);

/** Where a unit's blow lands: the near side of a building, or another unit. */
function struck(unit: Frame["units"][number], buildings: ReadonlyMap<number, Building>, frame: Frame): [number, number] | undefined {
  const [x, y] = [unit[2] / TILE, unit[3] / TILE];
  const b = buildings.get(unit[8]);
  const foe = frame.units.find((u) => u[0] === unit[8]);
  const at: [number, number] | undefined = b ? [clamp(x, b.x + 0.5, b.x + b.w - 0.5), clamp(y, b.y + 0.5, b.y + b.h - 0.5)]
    : foe && [foe[2] / TILE, foe[3] / TILE];
  return at && Math.hypot(at[0] - x, at[1] - y) <= ARM ? at : undefined;
}

/** The game's puff where shots and blows landed a moment ago. */
export function drawHits({ at, effect, moment, scene, since }: Brush) {
  const { landed, blows } = scene.history;
  const puff = (sub: number, x: number, y: number, up: number) => effect("hit", { type: "once", ms: since(sub) }, at(x, y, up));
  for (let i = lastAt(landed, moment.sub); i >= 0 && landed[i]!.sub > moment.sub - HIT_SUBS; i--) {
    const { sub, x, y, air } = landed[i]!;
    puff(sub, x / TILE, y / TILE, air ? AIR : GROUND);
  }
  const buildings = new Map(scene.layout.buildings.map((b) => [b.id, b]));
  for (let i = lastAt(blows, moment.sub); i >= 0 && blows[i]!.sub > moment.sub - HIT_SUBS; i--) {
    const spot = struck(blows[i]!.unit, buildings, moment.frame);
    if (spot) puff(blows[i]!.sub, ...spot, scene.flying.has(blows[i]!.unit[1]) ? 1.4 : 1);
  }
}
