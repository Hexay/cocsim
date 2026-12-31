import type { Frame } from "./api";
import { CLOAKED, PLAIN, type Tint } from "./batch";
import { type Facing, MOVED, type Way, facing, viewOf } from "./facing";
import { poseAt } from "./model";
import { drawBreath } from "./particles";
import type { Actions, Sprites } from "./parts";
import { TILE } from "./playback";
import { MAP, toScreen } from "./projection";
import { type Playing, drawSprite } from "./sprite";
import type { Brush } from "./brush";

const SHADE: Tint = [0, 0, 0, 0.3, 0, 0, 0, 1];
/** A flat circle as a strip, in the white corner of the first page. */
const DISC = Array.from({ length: 24 }, (_, i) => {
  const turn = (Math.ceil(i / 2) * (i % 2 ? 1 : -1) * Math.PI) / 12;
  return [Math.cos(turn), Math.sin(turn) * 0.6, 0.0005, 0.0005];
}).flat();

type Unit = Frame["units"][number];
type Action = "walk" | "idle" | "attack" | "die";

/** The art's units per unit of a model, matched by eye: the files don't say. */
const MODEL = 4.6;
const PUFF_MS = 700;
const ATTACKERS = 0;
/** The attack of what blows itself up, before the blast. */
const FUSE_MS = 500;
/** A unit that stands still goes on with its last attack this long. */
const SWING_MS = 1500;
/** Dragon, Baby Dragon and Super Dragon */
const FIRE = new Set([4_000_008, 4_000_023, 4_000_081]);

/** Draws a sprite character at [x, y, up] in tiles. */
export function act(
  brush: Brush, sprites: Sprites, actions: Actions, action: Action, faces: Facing, ms: number,
  [x, y, up = 0]: readonly [number, number, number?], tint?: Tint,
) {
  const chosen = actions[action] ?? actions.idle ?? actions.walk;
  if (!chosen) return;
  const attacks = action === "attack";
  const playing: Playing = { type: attacks && !chosen.loop ? "once" : "loop", ms: attacks && chosen.loop ? brush.ms : ms };
  drawSprite(brush.batch, sprites, chosen.clips[viewOf(faces, chosen.clips.length)], playing,
    brush.at(x, y, up, chosen.scale, chosen.clips.length > 1 && faces.mirrored), tint);
}

/** `middle`: the middle of each building in tiles, by id. `dying`: milliseconds since it fell. */
export function drawUnit(brush: Brush, middle: ReadonlyMap<number, readonly [number, number]>, unit: Unit, dying?: number) {
  const { scene, moment, size } = brush;
  const [id, data, px, py, , , team, level, target] = unit;
  const part = scene.art.unit(data, level);
  if (!part) return;
  const [x, y] = [px / TILE, py / TILE];
  const tint = moment.frame.invisible.includes(id) ? CLOAKED : PLAIN;
  const [from, to] = moment.heading.map((f) => f.units.find((n) => n[0] === id));
  let way: Way = to && from ? [to[2] - from[2], to[3] - from[3]] : [0, 0];
  const moving = Math.hypot(...way) > MOVED;
  const foe = middle.get(target) ?? moment.frame.units.filter((n) => n[0] === target).map((n) => [n[2] / TILE, n[3] / TILE] as const)[0];
  if (!moving) way = resting([x, y], foe, team);
  const fired = scene.history.sinceAttack(id, moment.sub) ?? (foe && scene.layout.bursts[data] ? lit(brush, id) : undefined) ?? Infinity;
  const doing: Action = dying !== undefined ? "die" : moving ? "walk" : fired < SWING_MS ? "attack" : "idle";
  const time = dying ?? (doing === "attack" ? fired : brush.ms + (id % 37) * 47);
  if (part.model) {
    const [sx, sy] = toScreen(brush.camera, x, y);
    shadow(brush, sx, sy, size * 26);
    const pose = poseAt(part.model, doing, time);
    const yaw = Math.atan2(way[0] - way[1], way[0] + way[1]);
    if (pose) brush.batch.model({ model: part.model, row: pose.row, x: sx, y: sy, yaw, scale: size * MODEL * pose.scale, tint });
    return;
  }
  const fading = 1 - (dying ?? 0) / PUFF_MS;
  const { actions } = part.entry;
  const faces = (moving && scene.history.facings.at(id, moment.sub)) || facing(way);
  if (actions && (dying === undefined || actions.die)) act(brush, part, actions, doing, faces, time, [x, y], dying === undefined ? tint : [1, 1, 1, fading, 0, 0, 0, 1]);
  if (dying !== undefined) brush.effect("smoke", { type: "once", ms: dying }, brush.at(x, y, 0.5, 0.5));
  if (doing === "attack" && FIRE.has(data) && foe) drawBreath(brush, [x, y, 2.6], foe);
}

/** Where something that stands still looks: at its target or, without one, an attacker at the village. */
function resting([x, y]: Way, foe: Way | undefined, team: number): Way {
  const aim = foe && Math.hypot(foe[0] - x, foe[1] - y) * TILE > MOVED ? foe : team === ATTACKERS ? [MAP / 2, MAP / 2] as const : undefined;
  return aim ? [aim[0] - x, aim[1] - y] : [1, 0];
}

/** Milliseconds into its only attack for a unit about to blow up, which dies before the attack is counted. */
function lit({ scene, since }: Brush, id: number): number | undefined {
  const time = FUSE_MS + since(scene.history.died.get(id) ?? Infinity);
  return time >= 0 ? time : undefined;
}

function shadow({ batch, scene }: Brush, px: number, py: number, radius: number) {
  const { white } = scene.art.atlas;
  batch.strip(white, DISC, [radius, 0, 0, radius, px, py], SHADE);
}
