import { expect, it } from "vitest";
import { type Batch, type Matrix, PLAIN, packStrips } from "./batch";
import type { Clip, Sprites } from "./parts";
import { type Playing, type Weapon, drawSprite } from "./sprite";

const SQUARE = [0, 0, 0, 0, 1, 0, 1, 0, 0, 1, 0, 1, 1, 1, 1, 1];
const clip = (more: Partial<Clip>): Clip => ({ rate: 10, frames: [[0, -1, -1], [0, 0, -1]], children: [1], blends: [0], ...more }) as Clip;
const art = (more: Partial<Clip> = {}): Sprites =>
  ({ page: 3, order: 0, shapes: { 1: [SQUARE] }, clips: { 2: clip(more) }, matrices: [[1, 0, 0, 1, 5, 0]], colors: [] }) as unknown as Sprites;
const HERE: Matrix = [1, 0, 0, 1, 0, 0];

/** How each of the calls drew sprite 2, and where a stamp's first corner is. */
function ways(sprites: Sprites, calls: readonly (readonly [Playing, Weapon?])[]): string[] {
  const seen: string[] = [];
  const batch = { strip: () => seen.push("strip"), stamp: (_: unknown, s: { places: Float32Array }) => seen.push(`stamp at ${s.places[0]}`) };
  for (const [playing, weapon] of calls) drawSprite(batch as unknown as Batch, sprites, 2, playing, HERE, PLAIN, weapon);
  return seen;
}

it("works a sprite out again only when its frame changes", () => {
  const at = (ms: number) => [{ type: "loop", ms }] as const;
  expect(ways(art(), [at(0), at(50), at(99), at(100), at(150), at(200)]))
    .toEqual(["strip", "stamp at 0", "stamp at 0", "strip", "stamp at 5", "strip"]);
});

it("never reuses a sprite that shows what its building does", () => {
  const call = [{ type: "loop", ms: 0 }, { aim: 0, awake: false, fired: undefined }] as const;
  expect(ways(art({ roles: ["aim"] } as Partial<Clip>), [call, call, call])).toEqual(["strip", "strip", "strip"]);
});

it("packs plain colors as exactly 1", () => {
  const { rest, corners } = packStrips({ page: 3 }, (strip) => strip(SQUARE, HERE, PLAIN));
  const [place, multiply, add] = rest;
  expect([place, multiply, add]).toEqual([0, 0x7f7f7f7f, ((3 << 2) | 1) * 2 ** 24]);
  expect([...corners]).toEqual([0, 1, 2, 1, 2, 3]);
});
