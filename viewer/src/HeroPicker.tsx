import { useState } from "react";
import type { Choice, Roster } from "./api";
import { useIcons } from "./artwork";
import { Card } from "./Card";
import { HeroGear } from "./HeroGear";

interface HeroPickerProps {
  roster: Roster;
  heroes: Choice["heroes"];
  onChange: (heroes: Choice["heroes"]) => void;
}

/** Which heroes come; the one last clicked shows its gear. */
export function HeroPicker({ roster, heroes, onChange }: HeroPickerProps) {
  const icons = useIcons();
  const [name, setName] = useState(heroes[0]?.name);
  const hero = heroes.find((h) => h.name === name) ?? heroes[0];
  const offer = roster.heroes.find((h) => h.name === hero?.name);
  const choose = (added: Roster["heroes"][number]) => {
    setName(added.name);
    if (heroes.some((h) => h.name === added.name)) return;
    const pet = roster.pets.find((p) => heroes.every((h) => h.pet !== p.name))?.name ?? null;
    onChange([...heroes, { name: added.name, equipment: added.wears, pet }]);
  };
  return (
    <>
      <section>
        <h3>Up to {roster.space.heroes} heroes</h3>
        <div className="cards">
          {roster.heroes.map((h) => {
            const comes = heroes.some((c) => c.name === h.name);
            return (
              <Card
                key={h.name} label={h.name} title={`${h.name}, level ${h.level}`} picture={icons[`heroes/${h.name}`]} named pressed={comes}
                disabled={!comes && heroes.length >= roster.space.heroes} onClick={() => choose(h)}
              />
            );
          })}
        </div>
      </section>
      {hero && offer && <HeroGear offer={offer} pets={roster.pets} hero={hero} heroes={heroes} onChange={onChange} />}
    </>
  );
}
