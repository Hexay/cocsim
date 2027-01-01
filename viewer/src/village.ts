import type { Base, Frame, Guard, Layout, Placeable, Settings } from "./api";
import { TILE } from "./playback";
import { MAP } from "./projection";

/** Tiles along the map's edge where nothing can stand. */
const EDGE = 1;

export interface Piece {
  id: number;
  table: Placeable["table"];
  name: string;
  level: number;
  x: number;
  y: number;
  /** in its other mode */
  other: boolean;
  settings: Settings;
  /** whatever else its row in the village says */
  rest: Record<string, unknown>;
}

export interface Village {
  townHall: number;
  pieces: Piece[];
  /** in the Clan Castle */
  guards: Guard[];
  rest: Record<string, unknown>;
}

/** "table/name" -> what can be placed */
export type Things = ReadonlyMap<string, Placeable>;
export const keyOf = (t: { table: string; name: string }) => `${t.table}/${t.name}`;

const given = ({ aim, weapon, crafted }: Settings): Settings => (
  { ...(aim === undefined ? {} : { aim }), ...(weapon ? { weapon } : {}), ...(crafted ? { crafted } : {}) });

export function fromBase({ town_hall, buildings, traps, heroes, clan_castle, ...rest }: Base): Village {
  const rows = [
    ...buildings.map(({ name, aim, weapon, crafted, ...row }) => (
      { table: "buildings" as const, name, settings: given({ aim, weapon, crafted }), row })),
    ...traps.map(({ name, ...row }) => ({ table: "traps" as const, name, settings: {}, row })),
    ...heroes.map(({ hero, ...row }) => ({ table: "heroes" as const, name: hero, settings: {}, row })),
  ];
  const pieces = rows.map(({ table, name, settings, row: { level, x, y, ...more } }, i) => (
    { id: i + 1, table, name, level, x, y, other: more.alt_mode ?? false, settings, rest: more }));
  return { townHall: town_hall, pieces, guards: clan_castle, rest };
}

export function toBase({ townHall, pieces, guards, rest }: Village): Base {
  const rows = (table: Piece["table"]) => pieces.filter((p) => p.table === table).map(({ name, level, x, y, other, settings, rest: more }) => (
    { ...more, ...settings, name, level, x, y, ...(other || "alt_mode" in more ? { alt_mode: other } : {}) }));
  return {
    ...rest, town_hall: townHall, buildings: rows("buildings"),
    clan_castle: pieces.some((p) => p.name === "Clan Castle") ? guards : [], traps: rows("traps"),
    heroes: rows("heroes").map(({ name, ...row }) => ({ ...row, hero: name })),
  };
}

/** A piece at another level, with a spell that level has. */
export function atLevel(piece: Piece, thing: Placeable, level: number): Piece {
  const { weapon } = piece.settings;
  const has = !weapon || thing.weapons.some((w) => w.name === weapon && w.level <= level);
  return { ...piece, level, settings: has ? piece.settings : { ...piece.settings, weapon: thing.weapons[0]?.name } };
}

/** What a piece looks like; settings.py says the same of a battle's buildings. */
function lookOf({ name, level, settings: { crafted } }: Piece, thing: Placeable): string {
  if (!crafted) return `${name}-${level}`;
  const total = crafted.modules.reduce((sum, module) => sum + module - 1, 0);
  const steps = thing.crafted.find((c) => c.name === crafted.name)?.steps ?? [];
  return `${crafted.name}-${1 + steps.filter((s) => total >= s).length}`;
}

/** "LavaLauncher" as "Lava Launcher" */
export const spaced = (name: string) => name.replace(/([a-z])([A-Z])/g, "$1 $2");

export const nextId = (village: Village) => Math.max(0, ...village.pieces.map((p) => p.id)) + 1;

export const countOf = (village: Village, name: string) => village.pieces.filter((p) => p.name === name).length;

const size = (things: Things, piece: Pick<Piece, "table" | "name">) => things.get(keyOf(piece)) ?? { w: 1, h: 1 };

export function pieceAt(village: Village, things: Things, x: number, y: number): Piece | undefined {
  return village.pieces.find((p) => {
    const { w, h } = size(things, p);
    return x >= p.x && x < p.x + w && y >= p.y && y < p.y + h;
  });
}

/** Ids of the pieces that stand on another or off the map. */
export function clashes(village: Village, things: Things): Set<number> {
  const [out, taken] = [new Set<number>(), new Map<number, number>()];
  for (const p of village.pieces) {
    const { w, h } = size(things, p);
    if (p.x < EDGE || p.y < EDGE || p.x + w > MAP - EDGE || p.y + h > MAP - EDGE) out.add(p.id);
    for (let x = p.x; x < p.x + w; x++) {
      for (let y = p.y; y < p.y + h; y++) {
        const other = taken.get(x * MAP + y);
        if (other !== undefined) out.add(p.id).add(other);
        taken.set(x * MAP + y, p.id);
      }
    }
  }
  return out;
}

/** The village as a battle that stands still, for Field to draw. */
export function asBattle(village: Village, things: Things): { frames: Frame[]; decisions: []; layout: Layout } {
  const known = village.pieces.flatMap((p) => {
    const thing = things.get(keyOf(p));
    return thing ? [{ ...thing, ...p, look: lookOf(p, thing), range: p.other ? thing.otherRange : thing.range }] : [];
  });
  const buildings = known.flatMap((p) => (p.class === "Trap" || p.class === "Hero" ? [] : [{ ...p, class: p.class }]));
  const heroes = known.filter((p) => p.table === "heroes");
  return {
    decisions: [],
    layout: {
      name: "", townHall: village.townHall, flying: [], bursts: {}, buildings, traps: known.filter((p) => p.table === "traps"), kinds: [], ring: [], closed: [],
    },
    frames: [{
      sub: 0, percent: 0, stars: 0, townHall: false, timeLeft: null, over: null, left: [], ready: [], hidden: [], invisible: [], traps: [], spells: [], shots: [], flown: [], away: [], recalled: null,
      buildings: buildings.map((b) => [b.id, 1, 1, b.settings.aim ?? 0, 0]),
      units: heroes.map((h) => [h.id, h.data, (h.x + h.w / 2) * TILE, (h.y + h.h / 2) * TILE, 1, 1, 1, h.level - 1, 0, 0]),
    }],
  };
}
