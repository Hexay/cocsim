import { added } from "./army";
import { useIcons } from "./artwork";
import { Card } from "./Card";

interface CardGridProps {
  table: "characters" | "spells";
  things: readonly { name: string; level: number; space: number }[];
  counts: Record<string, number>;
  /** room left, in the units of `space` */
  free: number;
  onChange: (counts: Record<string, number>) => void;
}

/** Cards with a count: a click adds one, a right-click takes one out. */
export function CardGrid({ table, things, counts, free, onChange }: CardGridProps) {
  const icons = useIcons();
  return (
    <div className="cards">
      {things.map(({ name, level, space }) => (
        <Card
          key={name} label={name} title={`${name}, level ${level}, takes ${space}. Click to add, right-click to take out.`}
          picture={icons[`${table}/${name}`]} count={counts[name]} named pressed={Boolean(counts[name])}
          disabled={space > free && !counts[name]}
          onClick={() => { if (space <= free) onChange(added(counts, name, 1)); }} onRemove={() => onChange(added(counts, name, -1))}
        />
      ))}
    </div>
  );
}
