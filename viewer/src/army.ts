import type { Choice, Counts, Roster } from "./api";

type Key = keyof Counts;
export const TABLES = { units: "characters", spells: "spells", sieges: "characters" } as const;
export const NOTHING: Counts = { units: {}, sieges: {}, spells: {} };
export const NO_ARMY: Choice = { ...NOTHING, heroes: [], castle: NOTHING };

/** Siege machines are counted, everything else takes housing space. */
export const things = (roster: Roster, key: Key) => (key === "sieges" ? roster.sieges.map((s) => ({ ...s, space: 1 })) : roster[key]);

export const taken = (roster: Roster, counts: Counts, key: Key) =>
  things(roster, key).reduce((sum, t) => sum + t.space * (counts[key][t.name] ?? 0), 0);

/** "210/220" */
export const fill = (roster: Roster, choice: Choice, key: Key, castle = false) =>
  `${taken(roster, castle ? choice.castle : choice, key)}/${(castle ? roster.castle : roster.space)[key]}`;

export function added(counts: Record<string, number>, name: string, by: number): Record<string, number> {
  const next = { ...counts, [name]: Math.max((counts[name] ?? 0) + by, 0) };
  if (!next[name]) delete next[name];
  return next;
}

/** Clan Castle troops ride in a siege machine, and there is none. */
export const stranded = ({ sieges, castle }: Choice) =>
  Object.keys(castle.units).length > 0 && !Object.keys({ ...sieges, ...castle.sieges }).length;
