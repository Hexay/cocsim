import type { Choice, Counts, Roster } from "./api";
import { CardGrid } from "./CardGrid";
import { HeroPicker } from "./HeroPicker";

interface ArmyPickerProps {
  roster: Roster;
  choice: Choice;
  /** "table/name" -> image address, for those with art */
  icons: Record<string, string>;
  onChange: (choice: Choice) => void;
}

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
const CASTLE = [
  { title: "Troops", key: "units", table: "characters" },
  { title: "Spells", key: "spells", table: "spells" },
  { title: "Siege machine", key: "sieges", table: "characters" },
] as const;

/** Siege machines are counted, everything else takes housing space. */
const things = (roster: Roster, key: keyof Counts) => (key === "sieges" ? roster.sieges.map((s) => ({ ...s, space: 1 })) : roster[key]);

const taken = (roster: Roster, counts: Counts, key: keyof Counts) =>
  things(roster, key).reduce((sum, t) => sum + t.space * (counts[key][t.name] ?? 0), 0);

export function ArmyPicker({ roster, choice, icons, onChange }: ArmyPickerProps) {
  const { castle } = choice;
  const carried = Object.keys(castle.units).length > 0 && !Object.keys({ ...choice.sieges, ...castle.sieges }).length;
  return (
    <div className="picker">
      <p className="quiet">
        Troops {taken(roster, choice, "units")}/{roster.space.units}, spells {taken(roster, choice, "spells")}/{roster.space.spells}.
        Click to add, right-click to remove.
      </p>
      {roster.heroes.length > 0 && (
        <HeroPicker roster={roster} heroes={choice.heroes} icons={icons} onChange={(heroes) => onChange({ ...choice, heroes })} />
      )}
      {GROUPS.map(({ title, key, table, group }) => {
        const shown = things(roster, key).filter((t) => t.group === group);
        return shown.length > 0 && (
          <details key={title} open={group === "elixir"}>
            <summary>{title}</summary>
            <CardGrid
              table={table} things={shown} counts={choice[key]} free={roster.space[key] - taken(roster, choice, key)} icons={icons}
              onChange={(counts) => onChange({ ...choice, [key]: counts })}
            />
          </details>
        );
      })}
      {roster.castle.units > 0 && (
        <details>
          <summary>
            Clan Castle: troops {taken(roster, castle, "units")}/{roster.castle.units}, spells {taken(roster, castle, "spells")}/{roster.castle.spells}
          </summary>
          {CASTLE.filter(({ key }) => roster.castle[key] > 0).map(({ title, key, table }) => (
            <section key={key}>
              <h3>{title}</h3>
              <CardGrid
                table={table} things={things(roster, key).filter((t) => t.group !== "squad")} counts={castle[key]}
                free={roster.castle[key] - taken(roster, castle, key)} icons={icons}
                onChange={(counts) => onChange({ ...choice, castle: { ...castle, [key]: counts } })}
              />
            </section>
          ))}
        </details>
      )}
      {carried && <p role="alert">Clan Castle troops ride in a siege machine: add one.</p>}
    </div>
  );
}
