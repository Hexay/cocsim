import type { Frame, Layout } from "./api";
import type { Art } from "./art";
import { TILE } from "./playback";
import { type Camera, scaleOf, toScreen } from "./projection";

/** What a person placed and the battle on screen does not show yet. */
export interface Arriving {
  key: number;
  kind: number;
  /** in 1/512 tile */
  x: number;
  y: number;
  /** when it joined the battle, or null until the server says */
  sub: number | null;
}

type Unit = Frame["units"][number];

/** Above every id of the battle's own. */
const FIRST_ID = 1_000_000_000;
const OURS = 0;
const FLAT = 0.75;

/** The ones the frame at `sub` lacks: a frame holds what was placed before it. */
export const stillArriving = (all: readonly Arriving[], sub: number) => all.filter((a) => a.sub === null || a.sub >= sub);

/** Troops and heroes as units that stand where they were put. */
export function asUnits(layout: Layout, arriving: readonly Arriving[]): Unit[] {
  return arriving.flatMap(({ key, kind, x, y }) => {
    const card = layout.kinds[kind];
    if (card?.method !== "deploy" && card?.method !== "hero") return [];
    return [[FIRST_ID + key, card.id, x, y, 1, 1, OURS, card.level - 1, 0, 0] satisfies Unit];
  });
}

/** Fetches what the army looks like before it is placed. */
export function fetchArmy(art: Art, layout: Layout) {
  for (const kind of layout.kinds) if (kind.table === "characters" || kind.table === "heroes") art.unit(kind.id, kind.level - 1);
}

export function drawLandings(g: CanvasRenderingContext2D, c: Camera, arriving: readonly Arriving[]) {
  const radius = Math.max(scaleOf(c) * 0.9, 8);
  g.strokeStyle = "#ffffffd9";
  g.lineWidth = 2;
  for (const { x, y } of arriving) {
    const [px, py] = toScreen(c, x / TILE, y / TILE);
    g.beginPath();
    g.ellipse(px, py, radius, radius * (c.view === "top" ? 1 : FLAT), 0, 0, 2 * Math.PI);
    g.stroke();
  }
}
