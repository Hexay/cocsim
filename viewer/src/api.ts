import { z } from "zod";

const int = z.number().int();
const place = z.tuple([int, int]);

const Menu = z.object({
  minds: z.array(z.string()),
  bases: z.array(z.object({ split: z.string(), index: int, name: z.string() })),
});

const Building = z.object({
  id: int,
  name: z.string(),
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

const Layout = z.object({
  name: z.string(),
  buildings: z.array(Building),
  traps: z.array(z.object({ name: z.string(), level: int, x: z.number(), y: z.number(), w: z.number() })),
  kinds: z.array(z.string()),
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
  /** id, hitpoints, full hitpoints, degrees its turret points from +x towards +y */
  buildings: z.array(z.tuple([int, z.number(), z.number(), z.number()])),
  traps: z.array(int),
  /** id, data, x, y, hitpoints, full hitpoints, team, level index, target's id or 0 */
  units: z.array(z.tuple([int, int, z.number(), z.number(), z.number(), z.number(), int, int, int])),
  /** id, data, x, y, team */
  spells: z.array(z.tuple([int, int, z.number(), z.number(), int])),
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
export const start = (split: string, index: number, mind: string, seed: number) =>
  call(Started, "start", { split, index, mind, seed });
export const advance = (id: number, until: number, frames: number, decisions: number) =>
  call(News, "advance", { id, until, frames, decisions });
export const tap = (id: number, kind: number, x: number, y: number) => call(Tapped, "tap", { id, kind, x, y });
export const fork = (id: number, sub: number, mind: string) => call(Started, "fork", { id, sub, mind });
export const replayUrl = (id: number) => `/api/replay/${id}`;
