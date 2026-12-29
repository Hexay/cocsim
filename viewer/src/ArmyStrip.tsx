import type { Choice, Counts } from "./api";
import { TABLES, added } from "./army";
import { useIcons } from "./artwork";
import { Card } from "./Card";

interface ArmyStripProps {
  choice: Choice;
  /** a click takes one out */
  onChange?: (choice: Choice) => void;
}

const KEYS = ["units", "sieges", "spells"] as const;

/** Everything in an army, side by side. */
export function ArmyStrip({ choice, onChange }: ArmyStripProps) {
  const icons = useIcons();
  const cards = (counts: Counts, change: (counts: Counts) => void, from = "") =>
    KEYS.flatMap((key) => Object.entries(counts[key]).map(([name, count]) => (
      <Card
        key={`${from}${key}/${name}`} label={name} title={`${name}${from}${onChange ? ": click to take one out" : ""}`} picture={icons[`${TABLES[key]}/${name}`]}
        count={count} onClick={onChange && (() => change({ ...counts, [key]: added(counts[key], name, -1) }))}
      />
    )));
  return (
    <div className={onChange ? "strip" : "strip still"}>
      {choice.heroes.map(({ name }) => (
        <Card
          key={name} label={name} picture={icons[`heroes/${name}`]}
          onClick={onChange && (() => onChange({ ...choice, heroes: choice.heroes.filter((h) => h.name !== name) }))}
        />
      ))}
      {cards(choice, (counts) => onChange?.({ ...choice, ...counts }))}
      {KEYS.some((key) => Object.keys(choice.castle[key]).length > 0) && <span className="from">Clan Castle</span>}
      {cards(choice.castle, (castle) => onChange?.({ ...choice, castle }), " from the Clan Castle")}
    </div>
  );
}
