import { z } from "zod";

const id = z.number().int();
const sprite = id.nullable();
const Actions = z.record(z.object({ clips: z.array(id), loop: z.boolean() }));

/** What python/cocsim/art/pack.py writes. */
const Pack = z.object({
  pages: z.array(z.string()),
  /** page, u, v of a white pixel */
  white: z.tuple([id, z.number(), z.number()]),
  /** per shape, its triangle strips: page, [x, y, u, v, ...] */
  shapes: z.record(z.array(z.tuple([id, z.array(z.number())]))),
  /** per frame, child, matrix and color, each an index or -1 for none */
  clips: z.record(z.object({ rate: z.number(), children: z.array(sprite), blends: z.array(id), frames: z.array(z.array(id)) })),
  matrices: z.array(z.array(z.number())),
  colors: z.array(z.array(z.number())),
  cast: z.object({
    buildings: z.record(z.object({
      sprites: z.array(sprite), base: sprite, ruin: sprite, turret: z.boolean(),
      guard: z.object({ actions: Actions, up: z.number() }).optional(),
    })),
    traps: z.record(sprite),
    units: z.record(Actions),
    shots: z.record(z.object({ sprite: id, up: z.number(), turns: z.boolean() })),
    icons: z.record(sprite),
    effects: z.record(sprite),
    ground: sprite,
  }),
});

export type Art = Omit<z.infer<typeof Pack>, "pages"> & { pages: ImageBitmap[] };
export type Actions = z.infer<typeof Actions>;

/** The downloaded art, or undefined when it was not downloaded (docs/viewer.md). */
export async function loadArt(): Promise<Art | undefined> {
  const reply = await fetch("/art/art.json");
  if (!reply.ok) return undefined;
  const pack = Pack.parse(await reply.json());
  const pages = await Promise.all(pack.pages.map(async (page) => {
    const image = await (await fetch(`/art/${page}`)).blob();
    return createImageBitmap(image, { premultiplyAlpha: "none", colorSpaceConversion: "none" });
  }));
  return { ...pack, pages };
}
