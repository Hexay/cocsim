import { useState } from "react";
import type { Choice, Menu, Roster } from "./api";
import { NO_ARMY, TABLES, fill, stranded, taken, things } from "./army";
import { ArmyShelf } from "./ArmyShelf";
import { ArmyStrip } from "./ArmyStrip";
import { CardGrid } from "./CardGrid";
import { HeroPicker } from "./HeroPicker";
import { Tabs } from "./Tabs";
import { Window } from "./Window";

interface ArmyWindowProps {
  menu: Menu;
  roster: Roster;
  choice: Choice;
  onChange: (choice: Choice) => void;
  onTownHall: (townHall: number) => void;
  onMenu: (menu: Menu) => void;
  onClose: () => void;
}

type Key = "units" | "spells" | "sieges";
const GROUPS: Record<Key, { group: string; title: string }[]> = {
  units: [
    { group: "elixir", title: "Troops" }, { group: "dark", title: "Dark troops" }, { group: "super", title: "Super troops" },
    { group: "squad", title: "Squads" }, { group: "event", title: "Event troops" },
  ],
  spells: [{ group: "elixir", title: "Spells" }, { group: "event", title: "Event spells" }],
  sieges: [{ group: "elixir", title: "Siege machines" }],
};
const CASTLE = [{ key: "units", title: "Troops" }, { key: "spells", title: "Spells" }, { key: "sieges", title: "Siege machine" }] as const;

export function ArmyWindow({ menu, roster, choice, onChange, onTownHall, onMenu, onClose }: ArmyWindowProps) {
  const [tab, setTab] = useState<Key | "heroes" | "castle" | "saved">("units");
  const { castle } = choice;
  const tabs = [
    { key: "units" as const, title: "Troops", note: fill(roster, choice, "units") },
    ...(roster.space.spells > 0 ? [{ key: "spells" as const, title: "Spells", note: fill(roster, choice, "spells") }] : []),
    ...(roster.heroes.length > 0 ? [{ key: "heroes" as const, title: "Heroes", note: `${choice.heroes.length}/${roster.space.heroes}` }] : []),
    ...(roster.space.sieges > 0 ? [{ key: "sieges" as const, title: "Siege", note: fill(roster, choice, "sieges") }] : []),
    ...(roster.castle.units > 0 ? [{ key: "castle" as const, title: "Clan Castle", note: fill(roster, choice, "units", true) }] : []),
    { key: "saved" as const, title: "Saved armies" },
  ];
  // another Town Hall may not have the tab that was open
  const open = tabs.some((t) => t.key === tab) ? tab : "units";
  return (
    <Window
      title="Your army" onClose={onClose}
      foot={(
        <>
          <label className="levels">
            Levels of
            <select aria-label="Attacks from" value={roster.townHall} onChange={(e) => onTownHall(Number(e.target.value))}>
              {menu.rosters.map((r) => <option key={r.townHall} value={r.townHall}>Town Hall {r.townHall}</option>)}
            </select>
          </label>
          <button type="button" onClick={() => onChange(NO_ARMY)}>Empty</button>
          <button type="button" className="green big" onClick={onClose}>Done</button>
        </>
      )}
    >
      <ArmyStrip choice={choice} onChange={onChange} />
      {stranded(choice) && <p role="alert">Clan Castle troops ride in a siege machine: add one.</p>}
      <div className="pinned"><Tabs tabs={tabs} chosen={open} onChoose={setTab} /></div>
      <div className="page">
        {open === "heroes" && <HeroPicker roster={roster} heroes={choice.heroes} onChange={(heroes) => onChange({ ...choice, heroes })} />}
        {open === "saved" && <ArmyShelf menu={menu} roster={roster} choice={choice} onChange={onChange} onMenu={onMenu} />}
        {(open === "units" || open === "spells" || open === "sieges") && GROUPS[open].map(({ group, title }) => {
          const some = things(roster, open).filter((t) => t.group === group);
          return some.length > 0 && (
            <section key={group}>
              <h3>{title}</h3>
              <CardGrid
                table={TABLES[open]} things={some} counts={choice[open]} free={roster.space[open] - taken(roster, choice, open)}
                onChange={(counts) => onChange({ ...choice, [open]: counts })}
              />
            </section>
          );
        })}
        {open === "castle" && CASTLE.filter(({ key }) => roster.castle[key] > 0).map(({ key, title }) => (
          <section key={key}>
            <h3>{title} {fill(roster, choice, key, true)}</h3>
            <CardGrid
              table={TABLES[key]} things={things(roster, key).filter((t) => t.group !== "squad")} counts={castle[key]}
              free={roster.castle[key] - taken(roster, castle, key)} onChange={(counts) => onChange({ ...choice, castle: { ...castle, [key]: counts } })}
            />
          </section>
        ))}
      </div>
    </Window>
  );
}
