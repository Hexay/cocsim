import type { Base, Frame, Layout, Placeable } from "./api";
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
  /** whatever else its row in the village says */
  rest: Record<string, unknown>;
}

export interface Village {
  townHall: number;
  pieces: Piece[];
  rest: Record<string, unknown>;
}

/** "table/name" -> what can be placed */
export type Things = ReadonlyMap<string, Placeable>;
export const keyOf = (t: { table: string; name: string }) => `${t.table}/${t.name}`;

export function fromBase({ town_hall, buildings, traps, heroes, ...rest }: Base): Village {
  const rows = [
    ...buildings.map(({ name, ...row }) => ({ table: "buildings" as const, name, row })),
    ...traps.map(({ name, ...row }) => ({ table: "traps" as const, name, row })),
    ...heroes.map(({ hero, ...row }) => ({ table: "heroes" as const, name: hero, row })),
  ];
  const pieces = rows.map(({ table, name, row: { level, x, y, alt_mode, ...more } }, i) => (
    { id: i + 1, table, name, level, x, y, other: alt_mode ?? false, rest: more }));
  return { townHall: town_hall, pieces, rest };
}

export function toBase({ townHall, pieces, rest }: Village): Base {
  const rows = (table: Piece["table"]) => pieces.filter((p) => p.table === table).map(({ name, level, x, y, other, rest: more }) => (
    { ...more, name, level, x, y, ...(other ? { alt_mode: true } : {}) }));
  return {
    ...rest, town_hall: townHall, buildings: rows("buildings"), traps: rows("traps"),
    heroes: rows("heroes").map(({ name, ...row }) => ({ ...row, hero: name })),
  };
}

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
    return thing ? [{ ...thing, ...p, range: p.other ? thing.otherRange : thing.range }] : [];
  });
  const buildings = known.flatMap((p) => (p.class === "Trap" || p.class === "Hero" ? [] : [{ ...p, class: p.class }]));
  const heroes = known.filter((p) => p.table === "heroes");
  return {
    decisions: [],
    layout: {
      name: "", townHall: village.townHall, flying: [], buildings, traps: known.filter((p) => p.table === "traps"), kinds: [], ring: [],
    },
    frames: [{
      sub: 0, percent: 0, stars: 0, townHall: false, timeLeft: null, over: null, left: [], ready: [], hidden: [], traps: [], spells: [], shots: [],
      buildings: buildings.map((b) => [b.id, 1, 1, 0, 0]),
      units: heroes.map((h) => [h.id, h.data, (h.x + h.w / 2) * TILE, (h.y + h.h / 2) * TILE, 1, 1, 1, h.level - 1, 0, 0]),
    }],
  };
}
