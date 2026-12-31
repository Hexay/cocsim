import type { Building, Frame, Layout } from "./api";
import { MAP } from "./projection";

/** Something of the village's own, and how near the viewer it stands. */
type Placed = { depth: number } & ({ building: Building; trap?: undefined } | { trap: Layout["traps"][number]; building?: undefined });

/** What a layout says of its buildings, by id. */
interface Plan {
  middle: ReadonlyMap<number, readonly [number, number]>;
  widths: ReadonlyMap<number, number>;
  walls: readonly Building[];
  wallIds: ReadonlySet<number>;
  /** back to front */
  order: readonly Placed[];
  seen: Seen | null;
}

/** What a frame says of a village, for looking things up. */
interface Seen {
  frame: Frame;
  states: ReadonlyMap<number, Frame["buildings"][number]>;
  hidden: ReadonlySet<number>;
  invisible: ReadonlySet<number>;
  sprung: ReadonlySet<number>;
  /** places of the walls that stand, as x * MAP + y */
  walls: ReadonlySet<number>;
}

const plans = new WeakMap<Layout, Plan>();

export function planOf(layout: Layout): Plan {
  const known = plans.get(layout);
  if (known) return known;
  const { buildings, traps } = layout;
  const walls = buildings.filter((b) => b.class === "Wall");
  const plan: Plan = {
    middle: new Map(buildings.map((b) => [b.id, [b.x + b.w / 2, b.y + b.h / 2] as const])),
    widths: new Map(buildings.map((b) => [b.id, b.w])),
    walls, wallIds: new Set(walls.map((b) => b.id)),
    order: [
      ...buildings.map((building) => ({ depth: building.x + building.y + (building.w + building.h) / 2, building })),
      ...traps.map((trap) => ({ depth: trap.x + trap.y, trap })),
    ].sort((a, b) => a.depth - b.depth),
    seen: null,
  };
  plans.set(layout, plan);
  return plan;
}

export function seenOf(layout: Layout, frame: Frame): Seen {
  const plan = planOf(layout);
  if (plan.seen?.frame === frame) return plan.seen;
  const states = new Map(frame.buildings.map((b) => [b[0], b]));
  return (plan.seen = {
    frame, states, hidden: new Set(frame.hidden), invisible: new Set(frame.invisible), sprung: new Set(frame.traps),
    walls: new Set(plan.walls.filter((b) => (states.get(b.id)?.[1] ?? 0) > 0).map((b) => b.x * MAP + b.y)),
  });
}
