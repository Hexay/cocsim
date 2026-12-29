import type { Frame } from "./api";
import type { Tint } from "./batch";
import { drawModel } from "./model";
import { drawBreath } from "./particles";
import type { Actions, Sprites } from "./parts";
import { TILE } from "./playback";
import { toScreen } from "./projection";
import { type Playing, drawSprite } from "./sprite";
import type { Brush } from "./brush";

type Unit = Frame["units"][number];
type Action = "walk" | "idle" | "attack" | "die";
type Way = readonly [dx: number, dy: number];

/** The art's units per unit of a model, matched by eye: the files don't say. */
const MODEL = 4.6;
const PUFF_MS = 700;
/** A unit that stands still goes on with its last attack this long. */
const SWING_MS = 1500;
/** Dragon, Baby Dragon and Super Dragon */
const FIRE = new Set([4_000_008, 4_000_023, 4_000_081]);

/** Up, side or down, and whether to mirror, for something heading that way on the map. */
function heading([dx, dy]: Way): { way: 0 | 1 | 2; mirrored: boolean } {
  const [across, down] = [dx - dy, dx + dy];
  return { way: Math.abs(down) < Math.abs(across) * 0.5 ? 1 : down < 0 ? 0 : 2, mirrored: across < 0 };
}

/** Draws a sprite character at [x, y, up] in tiles. */
export function act(
  brush: Brush, sprites: Sprites, actions: Actions, action: Action, way: Way, ms: number,
  [x, y, up = 0]: readonly [number, number, number?], tint?: Tint,
) {
  const chosen = actions[action] ?? actions.idle ?? actions.walk;
  if (!chosen) return;
  const facing = heading(way);
  const turned = chosen.clips.length === 3;
  const once = action === "attack" && !chosen.loop;
  const playing: Playing = { type: once ? "once" : "loop", ms: once ? ms : brush.ms };
  drawSprite(brush.batch, sprites, chosen.clips[turned ? facing.way : 0], playing,
    brush.at(x, y, up, chosen.scale, turned && facing.mirrored), tint);
}

/** `middle`: the middle of each building in tiles, by id. `dying`: milliseconds since it fell. */
export function drawUnit(brush: Brush, middle: ReadonlyMap<number, readonly [number, number]>, unit: Unit, dying?: number) {
  const { scene, moment, size } = brush;
  const [id, data, px, py, , , , level, target] = unit;
  const part = scene.art.unit(data, level);
  if (!part) return;
  const [x, y] = [px / TILE, py / TILE];
  const [from, to] = [moment.frame, moment.next].map((f) => f.units.find((n) => n[0] === id));
  let way: Way = to && from ? [to[2] - from[2], to[3] - from[3]] : [0, 0];
  const moving = Math.hypot(...way) > 4;
  const foe = middle.get(target) ?? moment.frame.units.filter((n) => n[0] === target).map((n) => [n[2] / TILE, n[3] / TILE] as const)[0];
  if (!moving) way = foe ? [foe[0] - x, foe[1] - y] : [1, 0];
  const fired = scene.history.sinceAttack(id, moment.sub) ?? Infinity;
  const doing: Action = dying !== undefined ? "die" : moving ? "walk" : fired < SWING_MS ? "attack" : "idle";
  const time = dying ?? (doing === "attack" ? fired : brush.ms + (id % 37) * 47);
  if (part.model) {
    const [sx, sy] = toScreen(brush.camera, x, y);
    shadow(brush, sx, sy, size * 26);
    drawModel(brush.batch, part.model, doing, time, Math.atan2(way[0] - way[1], way[0] + way[1]), sx, sy, size * MODEL);
    return;
  }
  const fading = 1 - (dying ?? 0) / PUFF_MS;
  if (part.entry.actions) act(brush, part, part.entry.actions, doing, way, time, [x, y], [1, 1, 1, fading, 0, 0, 0, 1]);
  if (dying !== undefined) brush.effect("smoke", { type: "once", ms: dying }, brush.at(x, y, 0.5, 0.5));
  if (doing === "attack" && FIRE.has(data) && foe) drawBreath(brush, [x, y, 2.6], foe);
}

function shadow({ batch, scene }: Brush, px: number, py: number, radius: number) {
  const { white } = scene.art.atlas;
  const points = Array.from({ length: 24 }, (_, i) => {
    const turn = (Math.ceil(i / 2) * (i % 2 ? 1 : -1) * Math.PI) / 12;
    return [Math.cos(turn) * radius, Math.sin(turn) * radius * 0.6, 0.0005, 0.0005];
  }).flat();
  batch.strip(white.page, points, [1, 0, 0, 1, px, py], [0, 0, 0, 0.3, 0, 0, 0, 1]);
}
