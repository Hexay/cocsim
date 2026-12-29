import type { Choice, Roster } from "./api";

interface ArmyPickerProps {
  roster: Roster;
  choice: Choice;
  /** "table/name" -> image address, for those with art */
  icons: Record<string, string>;
  onChange: (choice: Choice) => void;
}

type Counted = "units" | "spells" | "sieges";

const GROUPS = [
  { title: "Troops", key: "units", table: "characters", group: "elixir" },
  { title: "Dark troops", key: "units", table: "characters", group: "dark" },
  { title: "Super troops", key: "units", table: "characters", group: "super" },
  { title: "Spells", key: "spells", table: "spells", group: "elixir" },
  { title: "Siege machine", key: "sieges", table: "characters", group: "elixir" },
  { title: "Squads", key: "units", table: "characters", group: "squad" },
  { title: "Event troops", key: "units", table: "characters", group: "event" },
  { title: "Event spells", key: "spells", table: "spells", group: "event" },
] as const;

/** Housing space taken by one sort of thing. */
function taken(roster: Roster, choice: Choice, key: Counted): number {
  return roster[key].reduce((sum, t) => sum + (key === "sieges" ? 1 : t.space) * (choice[key][t.name] ?? 0), 0);
}

export function ArmyPicker({ roster, choice, icons, onChange }: ArmyPickerProps) {
  const change = (key: Counted, name: string, by: number) => {
    const counts = { ...choice[key], [name]: Math.max((choice[key][name] ?? 0) + by, 0) };
    if (!counts[name]) delete counts[name];
    onChange({ ...choice, [key]: counts });
  };
  const toggle = (hero: string) => onChange({
    ...choice, heroes: choice.heroes.includes(hero) ? choice.heroes.filter((h) => h !== hero) : [...choice.heroes, hero],
  });
  const face = (table: string, name: string) => {
    const icon = icons[`${table}/${name}`];
    return icon ? <img src={icon} alt="" /> : <span>{name}</span>;
  };
  return (
    <div className="picker">
      <p className="quiet">
        Troops {taken(roster, choice, "units")}/{roster.space.units}, spells {taken(roster, choice, "spells")}/{roster.space.spells}.
        Click to add, right-click to remove.
      </p>
      {roster.heroes.length > 0 && (
        <section>
          <h3>Heroes, up to {roster.space.heroes}</h3>
          <div className="cards">
            {roster.heroes.map((h) => {
              const chosen = choice.heroes.includes(h.name);
              return (
                <button
                  key={h.name} type="button" className="card" title={`${h.name}, level ${h.level}`} aria-pressed={chosen}
                  disabled={!chosen && choice.heroes.length >= roster.space.heroes} onClick={() => toggle(h.name)}
                >
                  {face("heroes", h.name)}
                </button>
              );
            })}
          </div>
        </section>
      )}
      {GROUPS.map(({ title, key, table, group }) => {
        const things = roster[key].filter((t) => t.group === group);
        const free = roster.space[key] - taken(roster, choice, key);
        return things.length > 0 && (
          <details key={title} open={group === "elixir"}>
            <summary>{title}</summary>
            <div className="cards">
              {things.map((t) => (
                <button
                  key={t.name} type="button" className="card" title={`${t.name}, level ${t.level}, space ${t.space}`}
                  aria-pressed={Boolean(choice[key][t.name])}
                  onClick={() => { if ((key === "sieges" ? 1 : t.space) <= free) change(key, t.name, 1); }}
                  onContextMenu={(e) => { e.preventDefault(); change(key, t.name, -1); }}
                  onKeyDown={(e) => { if (e.key === "Delete" || e.key === "Backspace") change(key, t.name, -1); }}
                >
                  {face(table, t.name)}
                  {choice[key][t.name] && <b>{choice[key][t.name]}</b>}
                </button>
              ))}
            </div>
          </details>
        );
      })}
    </div>
  );
}
