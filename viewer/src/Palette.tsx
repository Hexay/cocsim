import type { Placeable } from "./api";
import { type Village, countOf } from "./village";

interface PaletteProps {
  village: Village;
  placeable: readonly Placeable[];
  brush: Placeable | null;
  onBrush: (thing: Placeable | null) => void;
}

const GROUPS: { title: string; classes: Placeable["class"][] }[] = [
  { title: "Defenses", classes: ["Town Hall", "Defense", "Wall"] },
  { title: "Traps and heroes", classes: ["Trap", "Hero"] },
  { title: "Resources and army", classes: ["Resource", "Army", "Other"] },
];

/** Everything a Town Hall can have, with how many are still to be placed. */
export function Palette({ village, placeable, brush, onBrush }: PaletteProps) {
  return (
    <div className="palette">
      {GROUPS.map(({ title, classes }) => (
        <section key={title}>
          <h3>{title}</h3>
          <div className="row">
            {placeable.filter((t) => t.count > 0 && classes.includes(t.class)).map((thing) => {
              const left = Math.max(thing.count - countOf(village, thing.name), 0);
              return (
                <button
                  key={thing.name} type="button" aria-pressed={brush?.name === thing.name} disabled={left === 0}
                  onClick={() => onBrush(brush?.name === thing.name ? null : thing)}
                >
                  {thing.name} <b>{left}</b>
                </button>
              );
            })}
          </div>
        </section>
      ))}
    </div>
  );
}
