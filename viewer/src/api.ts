import { z } from "zod";

const int = z.number().int();
const place = z.tuple([int, int]);

/** How many of what an attacker brings, by name. */
const Counts = z.object({ units: z.record(int), sieges: z.record(int), spells: z.record(int) });
const Choice = Counts.extend({
  heroes: z.array(z.object({ name: z.string(), equipment: z.array(z.string()), pet: z.string().nullable() })),
  /** what the clan gave */
  castle: Counts,
});
const Levelled = z.object({ name: z.string(), level: int });
const Thing = z.object({ name: z.string(), level: int, space: int, group: z.string() });
const Roster = z.object({
  townHall: int,
  units: z.array(Thing),
  sieges: z.array(Thing),
  spells: z.array(Thing),
  heroes: z.array(Levelled.extend({ equipment: z.array(Levelled), wears: z.array(z.string()) })),
  pets: z.array(Levelled),
  space: z.object({ units: int, spells: int, sieges: int, heroes: int }),
  castle: z.object({ units: int, spells: int, sieges: int }),
  suggested: Choice,
});

const Menu = z.object({
  minds: z.array(z.string()),
  villages: z.array(z.object({ townHall: int, names: z.array(z.string()) })),
  replays: z.array(z.object({ name: z.string(), attacker: int, defender: int, choice: Choice })),
  rosters: z.array(Roster),
  ownVillages: z.array(z.object({ name: z.string(), townHall: int })),
  ownArmies: z.array(z.object({ name: z.string(), attacker: int, choice: Choice })),
});

/** A village as docs/scenarios.md describes it; what is not named here is kept as it is. */
const Settings = z.object({
  /** degrees from +x towards +y */
  aim: z.number().optional(),
  weapon: z.string().optional(),
  crafted: z.object({ name: z.string(), modules: z.array(int) }).optional(),
});
const Guard = z.object({ unit: z.string(), level: int, count: int });
const Placed = z.object({ level: int, x: int, y: int, alt_mode: z.boolean().optional() }).passthrough();
export const Base = z.object({
  town_hall: int,
  buildings: z.array(Placed.merge(Settings).extend({ name: z.string() }).passthrough()),
  clan_castle: z.array(Guard).default([]),
  traps: z.array(Placed.extend({ name: z.string() }).passthrough()).default([]),
  heroes: z.array(Placed.extend({ hero: z.string() }).passthrough()).default([]),
}).passthrough();
const Named = z.object({ name: z.string(), base: Base });

const Classes = z.enum(["Wall", "Town Hall", "Defense", "Resource", "Army", "Other"]);
const Building = z.object({
  id: int,
  /** the id its kind has in the game's tables */
  data: int, name: z.string(),
  level: int,
  x: z.number(),
  y: z.number(),
  w: z.number(),
  h: z.number(),
  class: Classes,
  range: z.number(),
  air: z.boolean(),
  /** in its other mode */
  other: z.boolean(),
  /** the name of what it looks like, and that one's level */
  look: z.string(),
});

/** Something a village can have: how many, up to which level, and its size in tiles. */
const Placeable = z.object({
  table: z.enum(["buildings", "traps", "heroes"]),
  data: int, name: z.string(),
  count: int,
  top: int,
  w: int,
  h: int,
  class: z.union([Classes, z.enum(["Trap", "Hero"])]),
  range: z.number(),
  otherRange: z.number(),
  air: z.boolean(),
  /** has another mode */
  modes: z.boolean(),
  /** degrees it covers if it is turned by hand, and by how many it turns */
  cone: z.number().nullable(),
  turn: int,
  /** what it can shoot, and the level that brings it */
  weapons: z.array(z.object({ name: z.string(), level: int })),
  /** what can be crafted on it, each module's highest level, and what the modules add up to, from 0, at each of its own */
  crafted: z.array(z.object({ name: z.string(), tops: z.array(int), steps: z.array(int) })),
  /** a new one's */
  fresh: Settings,
});
/** What can defend from a Clan Castle, and its room per level. */
const GuardsOffer = z.object({ units: z.array(z.object({ name: z.string(), level: int, space: int })), space: z.array(int) });

const Kind = z.object({
  label: z.string(), method: z.enum(["wait", "deploy", "hero", "spell", "ability", "carried", "redeploy"]), table: z.string(), name: z.string(),
  id: int, level: int, castle: z.boolean(),
});

const Layout = z.object({
  name: z.string(),
  townHall: int,
  /** ids of everything that flies */
  flying: z.array(int),
  /** ids of what explodes when it dies -> how many tiles wide */
  bursts: z.record(z.number()),
  buildings: z.array(Building),
  traps: z.array(z.object({ id: int, name: z.string(), level: int, x: z.number(), y: z.number(), w: z.number(), other: z.boolean() })),
  kinds: z.array(Kind),
  /** tiles where no troop can be put, as x * MAP + y */
  closed: z.array(int),
  ring: z.array(z.tuple([z.number(), z.number()])),
});

/** id, x, y, data */
/** id, x, y, data, the aim's x and y, how much of the way is flown from 0 to 1, 1 when it goes for something in the air */
const Shot = z.tuple([int, z.number(), z.number(), int, z.number(), z.number(), z.number(), int]);

/** id, data, x, y, hitpoints, full hitpoints, team, level index, target's id or 0, how often it attacked */
const Unit = z.tuple([int, int, z.number(), z.number(), z.number(), z.number(), int, int, int, int]);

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
  /** ids of the units and buildings that a spell or an ability cloaks */
  invisible: z.array(int),
  /** id, hitpoints, full hitpoints, degrees its turret points from +x towards +y, how often it attacked */
  buildings: z.array(z.tuple([int, z.number(), z.number(), z.number(), int])),
  /** ids of the triggered ones */
  traps: z.array(int),
  units: z.array(Unit),
  /** alive but off the map, as after a Recall */
  away: z.array(Unit),
  /** the icon of what the "redeploy" card places next */
  recalled: z.string().nullable(),
  /** id, data, x, y, team, radius in tiles */
  spells: z.array(z.tuple([int, int, z.number(), z.number(), int, z.number()])),
  shots: z.array(Shot),
  /** the shots at sub-steps between the frame before and this one */
  flown: z.array(z.tuple([int, z.array(Shot)])),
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

const Tap = z.object({ sub: int, kind: int, where: place.nullable(), refused: z.string().nullable() });

const News = z.object({
  frames: z.array(Frame),
  decisions: z.array(Decision),
  taps: z.array(Tap),
  over: z.string().nullable(),
});
const Started = News.extend({ id: int, layout: Layout });
const Tapped = z.object({ refused: z.string().nullable(), taps: z.array(Tap) });

/** The game's art on this computer: art_download.py. */
const ArtStatus = z.discriminatedUnion("type", [
  z.object({ type: z.literal("ready") }),
  z.object({ type: z.literal("unavailable") }),
  /** begun: an earlier download was stopped */
  z.object({ type: z.literal("absent"), begun: z.boolean() }),
  /** share: how much is done, from 0 to 1 */
  z.object({ type: z.literal("running"), doing: z.string(), share: z.number() }),
  z.object({ type: z.literal("failed"), error: z.string() }),
]);

export type ArtStatus = z.infer<typeof ArtStatus>;
export type Menu = z.infer<typeof Menu>;
export type Roster = z.infer<typeof Roster>;
export type Choice = z.infer<typeof Choice>;
export type Kind = z.infer<typeof Kind>;
export type Counts = z.infer<typeof Counts>;
export type Base = z.infer<typeof Base>;
export type Named = z.infer<typeof Named>;
export type Placeable = z.infer<typeof Placeable>;
export type Settings = z.infer<typeof Settings>;
export type Guard = z.infer<typeof Guard>;
export type GuardsOffer = z.infer<typeof GuardsOffer>;
export type VillageRef =
  | { type: "imported"; townHall: number; index: number }
  | { type: "own"; name: string }
  | { type: "starter" | "empty"; townHall: number }
  | { type: "base"; name: string; base: Base };
export interface Order {
  village: VillageRef;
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

type Answer = (path: string, body?: unknown) => Promise<unknown>;

async function overHttp(path: string, body?: unknown): Promise<unknown> {
  const init = body && { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) };
  const response = await fetch(`/api/${path}`, init || undefined);
  const value: unknown = await response.json();
  if (!response.ok) {
    throw new Error(z.object({ error: z.string() }).parse(value).error);
  }
  return value;
}

let answer: Answer = overHttp;
/** For the demo site, which has no server. */
export const answerWith = (other: Answer) => { answer = other; };

async function call<T>(schema: z.ZodType<T, z.ZodTypeDef, unknown>, path: string, body?: unknown): Promise<T> {
  return schema.parse(await answer(path, body));
}

export const getMenu = () => call(Menu, "menu");
export const start = (order: Order) => call(Started, "start", order);
export const watch = (name: string) => call(Started, "watch", { name });
export const advance = (id: number, until: number, frames: number, decisions: number) =>
  call(News, "advance", { id, until, frames, decisions });
export const tap = (id: number, kind: number, x: number, y: number) => call(Tapped, "tap", { id, kind, x, y });
export const fork = (id: number, sub: number, mind: string) => call(Started, "fork", { id, sub, mind });
export const play = (name: string, replay: unknown) => call(Started, "play", { name, replay });
export const edit = (id: number, taps: Pick<Tap, "sub" | "kind" | "where">[]) => call(Started, "edit", { id, taps });
export const getVillage = (ref: VillageRef) => call(Named, "village", ref);
export const getThings = (townHall: number) => call(z.object({ things: z.array(Placeable), guards: GuardsOffer }), "things", { townHall });
export const saveVillage = (name: string, value: Base) => call(Menu, "save", { shelf: "villages", name, value });
export const saveArmy = (name: string, value: { attacker: number; choice: Choice }) =>
  call(Menu, "save", { shelf: "armies", name, value });
export const remove = (shelf: "villages" | "armies", name: string) => call(Menu, "delete", { shelf, name });
export const readLink = (link: string) => call(z.object({ choice: Choice }), "readlink", { link });
export const writeLink = (choice: Choice) => call(z.object({ link: z.string() }), "writelink", { choice });
export const getArtStatus = () => call(ArtStatus, "art");
export const changeArt = (what: "start" | "stop") => call(ArtStatus, "art", { do: what });
/** null where there is no server to ask */
export const replayUrl = (id: number) => (answer === overHttp ? `/api/replay/${id}` : null);
