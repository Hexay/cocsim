import type { Building } from "./api";
import type { Art } from "./art";
import type { Brush } from "./brush";
import { TILE } from "./playback";
import { drawSprite } from "./sprite";

/** Tiles above the ground, by eye. */
const OVER: Record<Building["class"], number> = { Wall: 1, "Town Hall": 3.6, Defense: 2.8, Resource: 2.2, Army: 1.6, Other: 2 };
const [FLIER, HERO, TROOP] = [4.6, 3.2, 2.1];
const HEROES = 28;
const ATTACKERS = 0;
/** Pixels per unit of the art below which a bar can't be read. */
const LEAST = 0.42;

/** Whether the art has the game's bars: what an older cocsim downloaded lacks them. */
export const hasBars = (art: Art) => art.part("effects", "effects")?.entry.named.health != null;

/** The game's bars over everything that is hurt. */
export function drawHealthBars(brush: Brush) {
  const { at, batch, moment, scene, size } = brush;
  const effects = scene.art.part("effects", "effects");
  const scale = Math.max(1, LEAST / size);
  const bar = (name: string, share: number, x: number, y: number, up: number) => {
    const sprite = effects?.entry.named[name];
    const count = sprite == null ? 0 : (effects?.clips[sprite]?.frames.length ?? 0);
    if (count) drawSprite(batch, effects, sprite, { type: "frame", frame: Math.ceil(share * (count - 1)), ms: 0 }, at(x, y, up, scale));
  };
  const states = new Map(moment.frame.buildings.map((b) => [b[0], b]));
  const hidden = new Set(scene.hiddenThings ? [] : moment.frame.hidden);
  for (const b of scene.layout.buildings) {
    const [, left = 0, full = 1] = states.get(b.id) ?? [];
    if (left > 0 && left < full && b.class !== "Wall" && !hidden.has(b.id)) bar("health", left / full, b.x + b.w / 2, b.y + b.h / 2, OVER[b.class]);
  }
  for (const [, data, x, y, left, full, team] of moment.units) {
    if (left <= 0 || left >= full) continue;
    const up = scene.flying.has(data) ? FLIER : Math.floor(data / 1_000_000) === HEROES ? HERO : TROOP;
    bar(team === ATTACKERS ? "health" : "health_defender", left / full, x / TILE, y / TILE, up);
  }
}
