import type { Located } from "./atlas";
import type { Model } from "./model";
import { z } from "zod";

const id = z.number().int();
const sprite = id.nullish();
/** Looking at each of them takes longer than drawing them. */
const numbers = z.custom<number[]>((value) => Array.isArray(value) && (!value.length || typeof value[0] === "number"));
const Action = z.object({ clips: z.array(id), loop: z.boolean(), scale: z.number() });
const Actions = z.record(Action);

/** What python/cocsim/art/catalogue.py says of each sort of part. */
export const entries = {
  building: z.object({
    sprites: z.array(sprite), base: sprite, ruin: sprite, turret: z.boolean(),
    guard: z.object({ actions: Actions, count: id, up: z.number() }).optional(),
    /** where a wall shows one of its last four sprites */
    corners: z.array(z.enum(["end", "turn", "tee"])).optional(),
  }),
  trap: z.object({ set: sprite, sprung: sprite }),
  unit: z.object({ actions: Actions.optional() }),
  shot: z.object({
    views: z.array(id), up: z.number(), turns: z.boolean(), scale: z.number(),
    /** tiles it rises on its way, 0 when the tables don't say how many, null for a straight flight */
    arc: z.number().nullish(), shadow: sprite,
  }),
  icon: z.object({ sprite }),
  effects: z.object({
    named: z.record(sprite),
    spells: z.record(z.object({ drop: sprite, ring: sprite, ground: sprite, fill: sprite, spread: z.array(sprite) })),
  }),
  backdrop: z.object({ sprite }),
};
export type Entries = { [K in keyof typeof entries]: z.infer<(typeof entries)[K]> };

/** python/cocsim/art/states.py says what these mean. */
const Role = z.enum(["aim", "full", "fire"]);
const Span = z.tuple([id, id]);
const States = z.object({ asleep: Span, awake: Span.optional(), fire: Span.optional() });

const Motion = z.object({
  rate: z.number(),
  /** the frame it goes on from once it was played */
  start: id,
  scale: z.number(),
  /** its first row of bones */
  first: id,
  count: id,
});

/** What python/cocsim/art/parts.py writes. Places in the image are in pixels. */
export const File = z.object({
  /** pixels its image is wide and high */
  size: z.tuple([id, id]),
  /** per shape, its triangle strips: [x, y, u, v, ...] */
  shapes: z.record(z.array(numbers)),
  /** per frame, child, matrix and color, each an index or -1 for none */
  clips: z.record(z.object({
    rate: z.number(), children: z.array(id.nullable()), blends: z.array(id), frames: z.array(numbers),
    roles: z.array(Role.nullable()).optional(), states: States.optional(),
  })),
  matrices: z.array(numbers),
  colors: z.array(numbers),
  /** how many of each its own file has (readModel.ts) */
  model: z.object({
    vertices: id, bones: id, corners: id,
    /** no pose goes further from the middle */
    reach: z.number(),
    motions: z.record(Motion),
  }).nullable(),
  entry: z.unknown(),
});

export const Index = z.object({
  /** of the files, empty for art that is about to be drawn again */
  version: z.string().default(""),
  /** parts whose image is there at half its size too */
  halves: z.array(z.string()).default([]),
  parts: z.array(z.string()),
  /** id -> the part of each level */
  units: z.record(z.object({ looks: z.array(z.string().nullable()) })),
  /** event -> its takes, one of which plays */
  sounds: z.record(z.array(z.string())),
});

export type Motion = z.infer<typeof Motion>;
export type Actions = z.infer<typeof Actions>;
export type Index = z.infer<typeof Index>;
export type File = z.infer<typeof File>;
export type Sprites = Pick<z.infer<typeof File>, "shapes" | "clips" | "matrices" | "colors"> & Pick<Located, "page" | "order">;
export type Clip = z.infer<typeof File>["clips"][string];
export type Part<K extends keyof Entries> = Sprites & { model: Model | null; entry: Entries[K] };
