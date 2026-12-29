import type { Guard, GuardsOffer } from "./api";
import { CardGrid } from "./CardGrid";

interface GuardsPanelProps {
  offer: GuardsOffer;
  /** of the Clan Castle */
  level: number;
  guards: readonly Guard[];
  icons: Record<string, string>;
  onChange: (guards: Guard[]) => void;
}

/** The troops that come out of the Clan Castle to defend. */
export function GuardsPanel({ offer, level, guards, icons, onChange }: GuardsPanelProps) {
  const counts: Record<string, number> = {};
  for (const { unit, count } of guards) counts[unit] = (counts[unit] ?? 0) + count;
  const levels = new Map(guards.map((g) => [g.unit, g.level]));
  const units = offer.units.map((u) => ({ ...u, level: levels.get(u.name) ?? u.level }));
  const room = offer.space[level - 1] ?? 0;
  const taken = units.reduce((sum, u) => sum + u.space * (counts[u.name] ?? 0), 0);
  return (
    <div className="guards">
      <h3>Defending troops {taken}/{room}</h3>
      <CardGrid
        table="characters" things={units} counts={counts} free={room - taken} icons={icons}
        onChange={(next) => onChange(Object.entries(next).map(([unit, count]) => ({ unit, count, level: units.find((u) => u.name === unit)?.level ?? 1 })))}
      />
      <p className="quiet">Click to add, right-click to remove. They come out when an attacker gets close.</p>
    </div>
  );
}
