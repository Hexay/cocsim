import type { Frame } from "./api";

/** What happened between two frames that can be heard, named as python/cocsim/art/sounds.py names it. */
export function heard(before: Frame, after: Frame, walls: ReadonlySet<number>): string[] {
  const out: string[] = [];
  const fresh = <T extends readonly [number, ...unknown[]]>(old: T[], now: T[]) => {
    const known = new Set(old.map((o) => o[0]));
    return now.filter((n) => !known.has(n[0]));
  };
  const alive = (frame: Frame) => frame.units.filter((u) => u[4] > 0);
  for (const u of fresh(before.units, after.units)) out.push(`deploy/${u[1]}`);
  for (const u of fresh(alive(after), alive(before))) out.push(`die/${u[1]}`);
  for (const s of fresh(before.spells, after.spells)) out.push(`spell/${s[1]}`);
  for (const s of fresh(before.shots, after.shots)) out.push(`shot/${s[3]}`);
  const standing = new Set(before.buildings.filter((b) => b[1] > 0).map((b) => b[0]));
  if (after.buildings.some((b) => b[1] <= 0 && standing.has(b[0]) && !walls.has(b[0]))) out.push("destroyed");
  if (after.stars > before.stars) out.push(`star${after.stars}`);
  return out;
}
