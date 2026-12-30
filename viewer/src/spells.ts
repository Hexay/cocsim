import type { Frame } from "./api";
import type { Matrix } from "./batch";
import { type Brush, RISE } from "./brush";
import { facing, viewOf } from "./facing";
import { heightOf } from "./flight";
import { random } from "./particles";
import { TILE } from "./playback";
import { MAP, toScreen } from "./projection";
import { drawSprite, halfWidth } from "./sprite";

type Spell = Frame["spells"][number];

const LIGHTNING = 26_000_000;
const DROP_MS = 700;
/** How long one of the things that rise over a spell lasts. */
const RISE_MS = 1400;
/** Things rising at a time, per tile of the spell's radius. */
const RISING = 2.5;
const GLOW = [1, 1, 1, 0.35, 0, 0, 0, 1];
const FLAT = 0.75;

/** Where a sprite goes that spans a spell's reach. Some are drawn from above in the files, so height is set too. */
function spanning(brush: Brush, sprite: number | null | undefined, [, , x, y, , radius]: Spell): Matrix | undefined {
  const effects = brush.scene.art.part("effects", "effects");
  const extent = effects && sprite != null ? halfWidth(effects, sprite) : undefined;
  if (!extent) return undefined;
  const [px, py] = toScreen(brush.camera, x / TILE, y / TILE);
  const [edge] = toScreen(brush.camera, x / TILE + radius * Math.SQRT1_2, y / TILE - radius * Math.SQRT1_2);
  return [(edge - px) / extent.x, 0, 0, ((edge - px) * FLAT) / extent.y, px, py];
}

/** What spells lay on the ground. */
export function drawUnder(brush: Brush) {
  const { at, batch, moment, scene, since } = brush;
  const effects = scene.art.part("effects", "effects");
  for (const seen of moment.frame.spells) {
    const [id, data, x, y] = seen;
    const spell = effects?.entry.spells[data];
    const ms = since(scene.history.cast.get(id) ?? 0);
    const wide = spanning(brush, spell?.ring, seen);
    if (wide) drawSprite(batch, effects, spell?.ring, { type: "loop", ms }, wide);
    drawSprite(batch, effects, spell?.ground, { type: "loop", ms }, at(x / TILE, y / TILE));
  }
}

function drawRising(brush: Brush, sprites: readonly (number | null | undefined)[], [id, , x, y, , radius]: Spell, age: number) {
  const effects = brush.scene.art.part("effects", "effects");
  const count = Math.round(radius * RISING);
  for (let i = 0; sprites.length && i < count; i++) {
    const clock = age / RISE_MS + i / count;
    const seed = id + i * 31 + Math.floor(clock) * 101;
    const [turn, far, t] = [random(seed) * 2 * Math.PI, Math.sqrt(random(seed + 1)) * radius * 0.85, clock % 1];
    drawSprite(brush.batch, effects, sprites[i % sprites.length], { type: "loop", ms: t * RISE_MS },
      brush.at(x / TILE + Math.cos(turn) * far, y / TILE + Math.sin(turn) * far, t * 1.2, 1.3),
      [1, 1, 1, Math.min(4 * t, 1, 2 * (1 - t)) * 0.8, 0, 0, 0, 1]);
  }
}

function drawLightning({ camera, effect, ms, size }: Brush, [id, , x, y]: Spell, age: number) {
  const [px, py] = toScreen(camera, x / TILE, y / TILE);
  effect(`bolt${((Math.floor(ms / 90) + id) % 3) + 1}`, { type: "loop", ms }, [0, -3 * size, 1.5 * size, 0, px, py]);
  effect("fire", { type: "once", ms: age }, [2 * size, 0, 0, 2 * size, px, py]);
}

/** What flies, and what spells raise over the village. */
export function drawOver(brush: Brush) {
  const { at, batch, moment, scene, since } = brush;
  drawShots(brush);
  const effects = scene.art.part("effects", "effects");
  for (const seen of moment.frame.spells) {
    const [id, data, x, y] = seen;
    const age = since(scene.history.cast.get(id) ?? 0);
    const spell = effects?.entry.spells[data];
    const wide = spanning(brush, spell?.fill, seen);
    if (wide) drawSprite(batch, effects, spell?.fill, { type: "loop", ms: age }, wide, GLOW);
    drawRising(brush, spell?.spread ?? [], seen, age);
    if (data === LIGHTNING) drawLightning(brush, seen, age);
    else if (age < DROP_MS) drawSprite(batch, effects, spell?.drop, { type: "once", ms: age }, at(x / TILE, y / TILE));
  }
}

function drawShots({ at, batch, camera, moment, ms, scene, size }: Brush) {
  for (const flying of moment.shots) {
    const { data, x, y, way, whole, flown } = flying;
    const shot = scene.art.part("shot", `shots/${data}`);
    if (!shot || x < 0 || y < 0 || x > MAP * TILE || y > MAP * TILE) continue;
    const { views, turns, scale, up, arc, shadow } = shot.entry;
    const placed = (ahead: number) => toScreen(camera, (x + whole[0] * ahead) / TILE, (y + whole[1] * ahead) / TILE,
      heightOf(flying, Math.max(up * RISE, 0.8), arc, flown + ahead));
    const [px, py] = placed(0);
    const [nextX, nextY] = placed(0.01);
    drawSprite(batch, shot, shadow, { type: "loop", ms }, at(x / TILE, y / TILE));
    // drawn pointing down
    const turn = turns ? Math.atan2(nextY - py, nextX - px) - Math.PI / 2 : 0;
    const [cos, sin] = [Math.cos(turn) * size * scale, Math.sin(turn) * size * scale];
    const faces = facing(way);
    const side = views.length > 1 && faces.mirrored ? -1 : 1;
    drawSprite(batch, shot, views[viewOf(faces, views.length)], { type: "loop", ms }, [cos * side, sin * side, -sin, cos, px, py]);
  }
}
