interface CardGridProps {
  table: "characters" | "spells";
  things: readonly { name: string; level: number; space: number }[];
  counts: Record<string, number>;
  /** room left, in the units of `space` */
  free: number;
  /** "table/name" -> image address, for those with art */
  icons: Record<string, string>;
  onChange: (counts: Record<string, number>) => void;
}

/** Cards with a count: click to add, right-click or Delete to remove. */
export function CardGrid({ table, things, counts, free, icons, onChange }: CardGridProps) {
  const change = (name: string, by: number) => {
    const next = { ...counts, [name]: Math.max((counts[name] ?? 0) + by, 0) };
    if (!next[name]) delete next[name];
    onChange(next);
  };
  return (
    <div className="cards">
      {things.map(({ name, level, space }) => {
        const icon = icons[`${table}/${name}`];
        return (
          <button
            key={name} type="button" className="card" title={`${name}, level ${level}, space ${space}`} aria-pressed={Boolean(counts[name])}
            onClick={() => { if (space <= free) change(name, 1); }}
            onContextMenu={(e) => { e.preventDefault(); change(name, -1); }}
            onKeyDown={(e) => { if (e.key === "Delete" || e.key === "Backspace") change(name, -1); }}
          >
            {icon ? <img src={icon} alt="" /> : <span>{name}</span>}
            {counts[name] && <b>{counts[name]}</b>}
          </button>
        );
      })}
    </div>
  );
}
