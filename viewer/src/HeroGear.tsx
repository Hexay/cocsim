import type { Choice, Roster } from "./api";
import { useIcons } from "./artwork";
import { Card } from "./Card";

type Heroes = Choice["heroes"];
interface HeroGearProps {
  offer: Roster["heroes"][number];
  pets: Roster["pets"];
  hero: Heroes[number];
  heroes: Heroes;
  onChange: (heroes: Heroes) => void;
}

const SLOTS = 2;

/** What one hero wears and takes along. */
export function HeroGear({ offer, pets, hero, heroes, onChange }: HeroGearProps) {
  const icons = useIcons();
  const change = (more: Partial<Heroes[number]>) => heroes.map((h) => (h === hero ? { ...h, ...more } : h));
  const wear = (item: string) => {
    const worn = hero.equipment;
    // a third piece takes the place of the one worn longest
    onChange(change({ equipment: worn.includes(item) ? worn.filter((w) => w !== item) : [...worn.slice(worn.length >= SLOTS ? 1 : 0), item] }));
  };
  const take = (pet: string) => {
    if (hero.pet === pet) onChange(change({ pet: null }));
    else onChange(change({ pet }).map((h) => (h.name !== hero.name && h.pet === pet ? { ...h, pet: null } : h)));
  };
  return (
    <section className="gear">
      <header>
        <h3>{hero.name}</h3>
        <button type="button" onClick={() => onChange(heroes.filter((h) => h !== hero))}>Leave at home</button>
      </header>
      {offer.equipment.length > 0 && (
        <>
          <p>Equipment, up to {SLOTS}</p>
          <div className="cards">
            {offer.equipment.map((i) => (
              <Card
                key={i.name} label={i.name} title={`${i.name}, level ${i.level}`} picture={icons[`character_items/${i.name}`]} named
                pressed={hero.equipment.includes(i.name)} onClick={() => wear(i.name)}
              />
            ))}
          </div>
        </>
      )}
      {pets.length > 0 && (
        <>
          <p>Pet</p>
          <div className="cards">
            {pets.map((p) => {
              const other = heroes.find((h) => h !== hero && h.pet === p.name);
              return (
                <Card
                  key={p.name} label={p.name} title={`${p.name}, level ${p.level}${other ? `, now with the ${other.name}` : ""}`} picture={icons[`pets/${p.name}`]}
                  named pressed={hero.pet === p.name} onClick={() => take(p.name)}
                />
              );
            })}
          </div>
        </>
      )}
    </section>
  );
}
