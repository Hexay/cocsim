import type { Building, Frame } from "./api";

/** What happened between two frames that can be heard, named as python/cocsim/art/sounds.py names it. */
export function heard(before: Frame, after: Frame, buildings: ReadonlyMap<number, Pick<Building, "data" | "class">>): string[] {
  const out: string[] = [];
  const fresh = <T extends readonly [number, ...unknown[]]>(old: T[], now: T[]) => {
    const known = new Set(old.map((o) => o[0]));
    return now.filter((n) => !known.has(n[0]));
  };
  const alive = (frame: Frame) => [...frame.units, ...frame.away].filter((u) => u[4] > 0);
  for (const u of fresh(before.units, after.units)) out.push(`deploy/${u[1]}`);
  for (const u of fresh(alive(after), alive(before))) out.push(`die/${u[1]}`);
  const unitAttacks = new Map([...before.units, ...before.away].map((u) => [u[0], u[9]]));
  for (const u of after.units) if (u[9] > (unitAttacks.get(u[0]) ?? 0)) out.push(`attack/${u[1]}`);
  const was = new Map(before.buildings.map((b) => [b[0], b]));
  for (const [id, , , , attacks] of after.buildings) {
    if (attacks > (was.get(id)?.[4] ?? 0)) out.push(`attack/${buildings.get(id)?.data}`);
  }
  for (const s of fresh(before.spells, after.spells)) out.push(`spell/${s[1]}`);
  if (after.buildings.some((b) => b[1] <= 0 && (was.get(b[0])?.[1] ?? 0) > 0 && buildings.get(b[0])?.class !== "Wall")) out.push("destroyed");
  if (after.stars > before.stars) out.push(`star${after.stars}`);
  return out;
}
