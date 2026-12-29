import { z } from "zod";

const int = z.number().int();
const place = z.tuple([int, int]);

/** How many of what an attacker brings, by name. */
const Choice = z.object({
  units: z.record(int), sieges: z.record(int), spells: z.record(int), heroes: z.array(z.string()),
});
const Thing = z.object({ name: z.string(), level: int, space: int, group: z.string() });
const Roster = z.object({
  townHall: int,
  units: z.array(Thing),
  sieges: z.array(Thing),
  spells: z.array(Thing),
  heroes: z.array(z.object({ name: z.string(), level: int })),
  space: z.object({ units: int, spells: int, sieges: int, heroes: int }),
  suggested: Choice,
});

const Menu = z.object({
  minds: z.array(z.string()),
  villages: z.array(z.object({ townHall: int, names: z.array(z.string()) })),
  replays: z.array(z.object({ name: z.string(), attacker: int, defender: int, choice: Choice })),
  rosters: z.array(Roster),
});

const Building = z.object({
  id: int,
  /** the id its kind has in the game's tables */
  data: int, name: z.string(),
  level: int,
  x: z.number(),
  y: z.number(),
  w: z.number(),
  h: z.number(),
  class: z.enum(["Wall", "Town Hall", "Defense", "Resource", "Army", "Other"]),
  range: z.number(),
  air: z.boolean(),
  /** in its other mode */
  other: z.boolean(),
});

const Kind = z.object({
  label: z.string(), method: z.enum(["wait", "deploy", "hero", "spell", "ability"]), table: z.string(), name: z.string(),
  id: int, castle: z.boolean(),
});

const Layout = z.object({
  name: z.string(),
  townHall: int,
  /** ids of everything that flies */
  flying: z.array(int),
  buildings: z.array(Building),
  traps: z.array(z.object({ id: int, name: z.string(), level: int, x: z.number(), y: z.number(), w: z.number() })),
  kinds: z.array(Kind),
  ring: z.array(z.tuple([z.number(), z.number()])),
});

const Frame = z.object({
  sub: int,
  percent: z.number(),
  stars: int,
  townHall: z.boolean(),
  timeLeft: z.number().nullable(),
  over: z.string().nullable(),
  left: z.array(int),
  ready: z.array(z.boolean()),
  hidden: z.array(int),
  /** id, hitpoints, full hitpoints, degrees its turret points from +x towards +y, how often it attacked */
  buildings: z.array(z.tuple([int, z.number(), z.number(), z.number(), int])),
  /** ids of the triggered ones */
  traps: z.array(int),
  /** id, data, x, y, hitpoints, full hitpoints, team, level index, target's id or 0, how often it attacked */
  units: z.array(z.tuple([int, int, z.number(), z.number(), z.number(), z.number(), int, int, int, int])),
  /** id, data, x, y, team, radius in tiles */
  spells: z.array(z.tuple([int, int, z.number(), z.number(), int, z.number()])),
  /** id, x, y, data */
  shots: z.array(z.tuple([int, z.number(), z.number(), int])),
});

const Decision = z.object({
  sub: int,
  kind: int,
  where: place.nullable(),
  kinds: z.array(z.number()).nullable(),
  /** per kind: x, y, probability, likeliest first */
  places: z.array(z.array(z.tuple([int, int, z.number()]))),
  value: z.number().nullable(),
  score: z.number(),
});

const Tap = z.object({ sub: int, kind: int, where: place.nullable() });

const News = z.object({
  frames: z.array(Frame),
  decisions: z.array(Decision),
  taps: z.array(Tap),
  over: z.string().nullable(),
});
const Started = News.extend({ id: int, layout: Layout });
const Tapped = z.object({ refused: z.string().nullable(), taps: z.array(Tap) });

export type Menu = z.infer<typeof Menu>;
export type Roster = z.infer<typeof Roster>;
export type Choice = z.infer<typeof Choice>;
export type Kind = z.infer<typeof Kind>;
export interface Order {
  townHall: number;
  index: number;
  /** the attacker's Town Hall */
  attacker: number;
  choice: Choice;
  mind: string;
  seed: number;
}
export type Building = z.infer<typeof Building>;
export type Layout = z.infer<typeof Layout>;
export type Frame = z.infer<typeof Frame>;
export type Decision = z.infer<typeof Decision>;
export type Tap = z.infer<typeof Tap>;
export type News = z.infer<typeof News>;
export type Started = z.infer<typeof Started>;

async function call<T>(schema: z.ZodType<T>, path: string, body?: unknown): Promise<T> {
  const init = body && { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) };
  const response = await fetch(`/api/${path}`, init || undefined);
  const value: unknown = await response.json();
  if (!response.ok) {
    throw new Error(z.object({ error: z.string() }).parse(value).error);
  }
  return schema.parse(value);
}

export const getMenu = () => call(Menu, "menu");
export const start = (order: Order) => call(Started, "start", order);
export const watch = (name: string) => call(Started, "watch", { name });
export const advance = (id: number, until: number, frames: number, decisions: number) =>
  call(News, "advance", { id, until, frames, decisions });
export const tap = (id: number, kind: number, x: number, y: number) => call(Tapped, "tap", { id, kind, x, y });
export const fork = (id: number, sub: number, mind: string) => call(Started, "fork", { id, sub, mind });
export const replayUrl = (id: number) => `/api/replay/${id}`;
