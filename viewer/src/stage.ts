import type { Building, Layout } from "./api";
import { type Batch, type Matrix, CLOAKED, PLAIN, type Tint } from "./batch";
import { RISE, type Scene, makeBrush } from "./brush";
import { facing } from "./facing";
import { drawHealthBars } from "./healthBars";
import { drawHits } from "./hits";
import { COLLAPSE_MS, drawBlast, drawCollapse } from "./particles";
import { type Moment, TILE } from "./playback";
import { type Camera, MAP, SCENE, scaleOf } from "./projection";
import { layRedGround } from "./redGround";
import { drawOver, drawUnder } from "./spells";
import { type Playing, type Weapon, compose, drawSprite } from "./sprite";
import { act, drawUnit } from "./units";

const DYING_MS = 700;
const TRAP_MS = 1500;
/** Where the guards of a tower with several stand, back to front, in tiles from its middle. */
const TOGETHER = [[0, 0], [0.1, 0.8], [0.8, 0.1]] as const;
/** How long a guard goes on with an attack. */
const SHOOTING_MS = 1000;
/** A hero lies knocked out this long; the game leaves it there until the battle ends. */
const KNOCKED_OUT_MS = 600_000;
/** Where the ground's sprite holds the scenery, from the middle of the map. */
const SCENERY: Matrix = [1, 0, 0, 1, -1890.45, -1154.25];
const GHOST: Tint = [0.5, 0.5, 0.5, 0.5, 0, 0, 0, 1];

type Draw = { depth: number; draw: () => void };

/** What a village's layout says of its buildings, by id. */
interface Plan {
  middle: ReadonlyMap<number, readonly [number, number]>;
  widths: ReadonlyMap<number, number>;
  walls: readonly Building[];
  wallIds: ReadonlySet<number>;
}

const plans = new WeakMap<Layout, Plan>();

function planOf(layout: Layout): Plan {
  const known = plans.get(layout);
  if (known) return known;
  const walls = layout.buildings.filter((b) => b.class === "Wall");
  const plan = {
    middle: new Map(layout.buildings.map((b) => [b.id, [b.x + b.w / 2, b.y + b.h / 2] as const])),
    widths: new Map(layout.buildings.map((b) => [b.id, b.w])),
    walls, wallIds: new Set(walls.map((b) => b.id)),
  };
  plans.set(layout, plan);
  return plan;
}

export function drawStage(batch: Batch, camera: Camera, scene: Scene, moment: Moment) {
  const brush = makeBrush(batch, camera, scene, moment);
  const { at, since, ms } = brush;
  const { art, layout, history } = scene;
  const { frame } = moment;
  const { middle, widths, walls: allWalls, wallIds } = planOf(layout);
  const states = new Map(frame.buildings.map((b) => [b[0], b]));
  const hidden = new Set(frame.hidden);
  const invisible = new Set(frame.invisible);
  const sprung = new Set(frame.traps);
  const standing = (b: Building) => (states.get(b.id)?.[1] ?? 0) > 0;
  const walls = new Set(allWalls.filter(standing).map((b) => b.x * MAP + b.y));
  const look = (b: Building) => art.building(b.look, b.other);

  const [scenery, ground] = [art.part("backdrop", "scenery"), art.part("backdrop", "ground")];
  const [middleX, middleY, tile] = [camera.width / 2 + camera.panX, camera.height / 2 + camera.panY, scaleOf(camera)];
  const [across, down] = [SCENE.right - SCENE.left, SCENE.bottom - SCENE.top];
  batch.clip({ x: middleX + SCENE.left * tile, y: middleY + SCENE.top * tile, width: across * tile, height: down * tile });
  drawSprite(batch, scenery, scenery?.entry.sprite, { type: "loop", ms }, compose(at(MAP / 2, MAP / 2), SCENERY));
  drawSprite(batch, ground, ground?.entry.sprite, { type: "loop", ms }, at(MAP / 2, MAP / 2));
  batch.clip(null);
  if (scene.red) layRedGround(batch, camera, scene.red.ground, scene.red.strength);
  for (const b of layout.buildings) {
    const part = look(b);
    if (standing(b) && !hidden.has(b.id)) drawSprite(batch, part, part?.entry.base, { type: "loop", ms }, at(b.x, b.y));
  }

  function building(b: Building) {
    const part = look(b);
    if (!part || (hidden.has(b.id) && !scene.hiddenThings)) return;
    if (!standing(b)) {
      drawSprite(batch, part, part.entry.ruin, { type: "once", ms: since(history.ruined.get(b.id) ?? 0) }, at(b.x, b.y));
      return;
    }
    const join = b.class === "Wall" ? Number(walls.has((b.x - 1) * MAP + b.y)) + 2 * Number(walls.has(b.x * MAP + b.y - 1)) : 0;
    const state = states.get(b.id);
    const aim = moment.turning.get(b.id) ?? state?.[3] ?? 0;
    const fired = history.sinceAttack(b.id, moment.sub);
    const weapon: Weapon = { aim: ((Math.round(aim) % 360) + 360) % 360, awake: fired !== undefined || (state?.[1] ?? 0) < (state?.[2] ?? 0), fired };
    const playing: Playing = part.entry.turret ? { type: "frame", frame: weapon.aim, ms } : { type: "loop", ms };
    const tint = hidden.has(b.id) ? GHOST : invisible.has(b.id) ? CLOAKED : PLAIN;
    drawSprite(batch, part, part.entry.sprites[join], playing, at(b.x, b.y), tint, weapon);
    const { guard } = part.entry;
    if (guard) {
      const turn = (aim * Math.PI) / 180;
      const shooting = fired !== undefined && fired < SHOOTING_MS;
      for (const [dx, dy] of guard.count > 1 ? TOGETHER.slice(0, guard.count) : [[0, 0]] as const) {
        act(brush, part, guard.actions, shooting ? "attack" : "idle", facing([Math.cos(turn), Math.sin(turn)]), shooting ? fired : ms,
          [b.x + b.w / 2 + dx, b.y + b.h / 2 + dy, guard.up * RISE], tint);
      }
    }
  }

  function trap(t: Layout["traps"][number]) {
    const part = art.part("trap", `traps/${t.name}-${t.level}`);
    const age = since(history.sprung.get(t.id) ?? 0);
    if (sprung.has(t.id)) {
      if (age < TRAP_MS) drawSprite(batch, part, part?.entry.sprung ?? part?.entry.set, { type: "once", ms: age }, at(t.x, t.y));
    } else if (scene.hiddenThings) {
      drawSprite(batch, part, part?.entry.set, { type: "frame", frame: 0, ms }, at(t.x, t.y));
    }
  }

  const queue: Draw[] = layout.buildings.map((b) => ({ depth: b.x + b.y + (b.w + b.h) / 2, draw: () => building(b) }));
  for (const t of layout.traps) queue.push({ depth: t.x + t.y, draw: () => trap(t) });
  const above: Draw[] = [];
  const add = (u: (typeof moment.units)[number], draw: () => void) =>
    (scene.flying.has(u[1]) ? above : queue).push({ depth: (u[2] + u[3]) / TILE, draw });
  for (const u of moment.units) if (u[4] > 0) add(u, () => drawUnit(brush, middle, u));
  for (const { sub, unit } of history.fallen) {
    const age = since(sub);
    const lies = art.unit(unit[1], unit[7])?.model?.motions.die ? KNOCKED_OUT_MS : DYING_MS;
    if (age >= 0 && age < lies) add(unit, () => drawUnit(brush, middle, unit, age));
  }

  drawUnder(brush);
  const byDepth = (a: Draw, b: Draw) => a.depth - b.depth;
  for (const item of [...queue.sort(byDepth), ...above.sort(byDepth)]) item.draw();

  for (const [id, fell] of history.ruined) {
    const [spot, age] = [middle.get(id), since(fell)];
    if (!spot || age < 0 || age > COLLAPSE_MS || wallIds.has(id)) continue;
    drawCollapse(brush, spot, widths.get(id) ?? 1, id, age);
  }
  for (const { sub, unit } of history.fallen) {
    const [wide, age] = [layout.bursts[unit[1]], since(sub)];
    if (wide && age >= 0 && age < COLLAPSE_MS) drawBlast(brush, [unit[2] / TILE, unit[3] / TILE], wide, unit[0], age);
  }
  drawHits(brush);
  drawOver(brush);
  drawHealthBars(brush);
  batch.flush();
}
