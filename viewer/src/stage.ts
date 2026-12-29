import type { Building, Frame, Layout } from "./api";
import type { Actions, Art } from "./art";
import { type Batch, type Matrix, PLAIN, type Tint } from "./batch";
import type { History } from "./history";
import { drawModel } from "./model";
import { type Moment, SUB_MS, TILE } from "./playback";
import { type Camera, MAP, scaleOf, toScreen } from "./projection";
import { compose, drawSprite, type Playing } from "./sprite";

/** The art's units per half tile across. */
const ART_TILE = 32;
const LIGHTNING = 26_000_000;
const RAGE = 26_000_002;
const DRAGON = 4_000_008;
const BLAST_MS = 900;
/** The art's units per unit of a hero's model, matched by eye: the files don't say. */
const HERO = 4.6;
/** Where the ground's sprite holds the scenery, from the middle of the map. */
const SCENERY: Matrix = [1, 0, 0, 1, -1890.45, -1154.25];
const GHOST: Tint = [0.5, 0.5, 0.5, 0.5, 0, 0, 0, 1];

type Draw = { depth: number; draw: () => void };
type Action = "walk" | "idle" | "attack" | "die";

export interface Scene {
  art: Art;
  layout: Layout;
  history: History;
  hiddenThings: boolean;
}

/** Up, side or down, and whether to mirror, for something heading (dx, dy) on the map. */
function heading(dx: number, dy: number): { way: 0 | 1 | 2; mirrored: boolean } {
  const [across, down] = [dx - dy, dx + dy];
  return { way: Math.abs(down) < Math.abs(across) * 0.5 ? 1 : down < 0 ? 0 : 2, mirrored: across < 0 };
}

export function drawStage(batch: Batch, c: Camera, scene: Scene, moment: Moment) {
  const { art, layout, history } = scene;
  const { frame, next, sub } = moment;
  const ms = sub * SUB_MS;
  const size = scaleOf(c) / ART_TILE;
  const at = (x: number, y: number, up = 0, k = 1, mirrored = false): Matrix => {
    const [px, py] = toScreen(c, x, y, up);
    return [mirrored ? -size * k : size * k, 0, 0, size * k, px, py];
  };
  const since = (start: number) => (sub - start) * SUB_MS;
  const effect = (name: string, playing: Playing, m: Matrix, tint?: Tint) => drawSprite(batch, art, art.cast.effects[name], playing, m, tint);

  const act = (actions: Actions, action: Action, dx: number, dy: number, time: number, x: number, y: number, up = 0) => {
    const chosen = actions[action] ?? actions.idle ?? actions.walk;
    if (!chosen) return;
    const { way, mirrored } = heading(dx, dy);
    const playing: Playing = { type: action === "die" ? "once" : "loop", ms: time };
    drawSprite(batch, art, chosen.clips[chosen.clips.length === 3 ? way : 0], playing, at(x, y, up, 1, chosen.clips.length === 3 && mirrored));
  };

  const middle = new Map(layout.buildings.map((b) => [b.id, [b.x + b.w / 2, b.y + b.h / 2] as const]));
  const states = new Map(frame.buildings.map((b) => [b[0], b]));
  const hidden = new Set(frame.hidden);
  const standing = (b: Building) => (states.get(b.id)?.[1] ?? 0) > 0;
  const walls = new Set(layout.buildings.filter((b) => b.class === "Wall" && standing(b)).map((b) => b.x * MAP + b.y));
  const queue: Draw[] = [];

  drawSprite(batch, art, art.cast.scenery, { type: "loop", ms }, compose(at(MAP / 2, MAP / 2), SCENERY));
  drawSprite(batch, art, art.cast.ground, { type: "loop", ms }, at(MAP / 2, MAP / 2));
  for (const b of layout.buildings) {
    if (standing(b) && !hidden.has(b.id)) drawSprite(batch, art, look(b)?.base, { type: "loop", ms }, at(b.x, b.y));
  }

  function look(b: Building) {
    return art.cast.buildings[`${b.name}/${b.level}${b.other ? "+" : ""}`];
  }

  function building(b: Building) {
    const found = look(b);
    if (!found || (hidden.has(b.id) && !scene.hiddenThings)) return;
    if (!standing(b)) {
      drawSprite(batch, art, found.ruin, { type: "once", ms: since(history.ruined.get(b.id) ?? 0) }, at(b.x, b.y));
      return;
    }
    const join = b.class === "Wall" ? Number(walls.has((b.x - 1) * MAP + b.y)) + 2 * Number(walls.has(b.x * MAP + b.y - 1)) : 0;
    const aim = states.get(b.id)?.[3] ?? 0;
    const playing: Playing = found.turret ? { type: "frame", frame: ((aim % 360) + 360) % 360, ms } : { type: "loop", ms };
    drawSprite(batch, art, found.sprites[join], playing, at(b.x, b.y), hidden.has(b.id) ? GHOST : PLAIN);
    if (found.guard) {
      const turn = (aim * Math.PI) / 180;
      act(found.guard.actions, "idle", Math.cos(turn), Math.sin(turn), ms, b.x + b.w / 2, b.y + b.h / 2, found.guard.up);
    }
  }

  function unit(u: Frame["units"][number], action?: Action, time = ms) {
    const [id, data, x, y, , , , level, target] = u;
    const actions = art.cast.units[`${data}/${level}`];
    const model = art.models[art.cast.heroes[data] ?? ""];
    if (!actions && !model) return;
    const to = next.units.find((n) => n[0] === id);
    const from = frame.units.find((n) => n[0] === id);
    let [dx, dy] = to && from ? [to[2] - from[2], to[3] - from[3]] : [0, 0];
    const moving = Math.hypot(dx, dy) > 4;
    const foe = middle.get(target) ?? frame.units.filter((n) => n[0] === target).map((n) => [n[2] / TILE, n[3] / TILE] as const)[0];
    if (!moving) [dx, dy] = foe ? [foe[0] - x / TILE, foe[1] - y / TILE] : [1, 0];
    const doing = action ?? (moving ? "walk" : foe ? "attack" : "idle");
    if (model) {
      if (doing === "die") return;
      const [px, py] = toScreen(c, x / TILE, y / TILE);
      shadow(px, py, size * 26);
      drawModel(batch, model, doing, time, Math.atan2(dx - dy, dx + dy), px, py, size * HERO);
      return;
    }
    if (actions) act(actions, doing, dx, dy, time + (id % 37) * 47, x / TILE, y / TILE);
    if (doing === "attack" && data === DRAGON && foe) breath(x / TILE, y / TILE, foe[0], foe[1]);
  }

  function shadow(px: number, py: number, radius: number) {
    const [page, u, v] = art.white;
    const points = Array.from({ length: 24 }, (_, i) => {
      const turn = (Math.ceil(i / 2) * (i % 2 ? 1 : -1) * Math.PI) / 12;
      return [Math.cos(turn) * radius, Math.sin(turn) * radius * 0.6, u, v];
    }).flat();
    batch.strip(page, points, [1, 0, 0, 1, px, py], [0, 0, 0, 0.3, 0, 0, 0, 1]);
  }

  function breath(x: number, y: number, tx: number, ty: number) {
    const [px, py] = toScreen(c, x, y, 2.6);
    const [qx, qy] = toScreen(c, tx, ty, 0.8);
    for (let i = 0; i < 7; i++) {
      const t = ((ms / 600 + i / 7) % 1);
      const k = size * (0.25 + t * 0.7);
      effect("blast", { type: "frame", frame: Math.floor(t * 6), ms }, [k, 0, 0, k, px + (qx - px) * t, py + (qy - py) * t],
        [1, 1, 1, 1 - t * 0.6, 0, 0, 0, 1]);
    }
  }

  for (const b of layout.buildings) queue.push({ depth: b.x + b.y + (b.w + b.h) / 2, draw: () => building(b) });
  if (scene.hiddenThings) {
    for (const t of layout.traps) {
      queue.push({ depth: t.x + t.y, draw: () => drawSprite(batch, art, art.cast.traps[`${t.name}/${t.level}`], { type: "frame", frame: 0, ms }, at(t.x, t.y)) });
    }
  }
  const flying: Draw[] = [];
  for (const u of moment.units) {
    if (u[4] > 0) (u[1] === DRAGON ? flying : queue).push({ depth: (u[2] + u[3]) / TILE, draw: () => unit(u) });
  }
  const byDepth = (a: Draw, b: Draw) => a.depth - b.depth;

  for (const [id, data, x, y] of frame.spells) {
    if (data !== RAGE) continue;
    effect("rageRing", { type: "loop", ms: since(history.cast.get(id) ?? 0) }, at(x / TILE, y / TILE));
  }
  for (const item of queue.sort(byDepth)) item.draw();
  for (const item of flying.sort(byDepth)) item.draw();

  for (const [id, fell] of history.ruined) {
    const [spot, age] = [middle.get(id), since(fell)];
    if (!spot || age < 0 || age > BLAST_MS || walls.has(id)) continue;
    effect("smoke", { type: "once", ms: age }, at(spot[0], spot[1], 0, 1.2));
    effect("blast", { type: "once", ms: age / 2 }, at(spot[0], spot[1], 0.5, 1.2));
  }
  for (const { sub: fell, unit: u } of history.fallen) {
    const age = since(fell);
    if (age >= 0 && age < BLAST_MS) unit(u, "die", age);
  }
  for (const [id, x, y, data] of moment.shots) {
    const shot = art.cast.shots[data];
    if (!shot) continue;
    const [to, from] = [next.shots.find((s) => s[0] === id), frame.shots.find((s) => s[0] === id)];
    const [px, py] = toScreen(c, x / TILE, y / TILE, Math.max(shot.up, 0.8));
    let turn = 0;
    if (shot.turns && to && from) {
      const [ax, ay] = toScreen(c, from[1] / TILE, from[2] / TILE);
      const [bx, by] = toScreen(c, to[1] / TILE, to[2] / TILE);
      turn = Math.atan2(by - ay, bx - ax);
    }
    const [cos, sin] = [Math.cos(turn) * size, Math.sin(turn) * size];
    drawSprite(batch, art, shot.sprite, { type: "loop", ms }, [cos, sin, -sin, cos, px, py]);
  }
  for (const [id, data, x, y] of frame.spells) {
    const age = since(history.cast.get(id) ?? 0);
    if (data === RAGE) {
      effect("rageSmoke", { type: "loop", ms: age }, at(x / TILE, y / TILE), [1, 1, 1, 0.7, 0, 0, 0, 1]);
      if (age < 700) effect("rageDrop", { type: "once", ms: age }, at(x / TILE, y / TILE));
    } else if (data === LIGHTNING) {
      const bolt = (Math.floor(ms / 90) + id) % 3;
      effect(`bolt${bolt + 1}`, { type: "loop", ms }, at(x / TILE, y / TILE));
      effect("blast", { type: "loop", ms: age }, at(x / TILE, y / TILE));
    }
  }
  batch.flush();
}
