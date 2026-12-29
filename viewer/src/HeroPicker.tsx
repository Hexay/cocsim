import type { Choice, Roster } from "./api";

interface HeroPickerProps {
  roster: Roster;
  heroes: Choice["heroes"];
  icons: Record<string, string>;
  onChange: (heroes: Choice["heroes"]) => void;
}

const SLOTS = [0, 1];

/** Which heroes come, and what each wears and takes along. */
export function HeroPicker({ roster, heroes, icons, onChange }: HeroPickerProps) {
  const toggle = (hero: Roster["heroes"][number]) => {
    const others = heroes.filter((h) => h.name !== hero.name);
    if (others.length < heroes.length) return onChange(others);
    const pet = roster.pets.find((p) => heroes.every((h) => h.pet !== p.name))?.name ?? null;
    onChange([...heroes, { name: hero.name, equipment: hero.wears, pet }]);
  };
  const change = (name: string, more: Partial<Choice["heroes"][number]>) =>
    onChange(heroes.map((h) => (h.name === name ? { ...h, ...more } : h)));
  return (
    <section>
      <h3>Heroes, up to {roster.space.heroes}</h3>
      <div className="cards">
        {roster.heroes.map((h) => {
          const [chosen, icon] = [heroes.some((c) => c.name === h.name), icons[`heroes/${h.name}`]];
          return (
            <button
              key={h.name} type="button" className="card" title={`${h.name}, level ${h.level}`} aria-pressed={chosen}
              disabled={!chosen && heroes.length >= roster.space.heroes} onClick={() => toggle(h)}
            >
              {icon ? <img src={icon} alt={h.name} /> : <span>{h.name}</span>}
            </button>
          );
        })}
      </div>
      {heroes.map((hero) => {
        const items = roster.heroes.find((h) => h.name === hero.name)?.equipment ?? [];
        return (items.length > 0 || roster.pets.length > 0) && (
          <fieldset key={hero.name} className="gear">
            <legend>{hero.name}</legend>
            {items.length > 0 && SLOTS.map((slot) => (
              <select
                key={slot} aria-label={`${hero.name}'s equipment ${slot + 1}`} value={hero.equipment[slot] ?? ""}
                onChange={(e) => change(hero.name, {
                  equipment: SLOTS.map((s) => (s === slot ? e.target.value : hero.equipment[s] ?? "")).filter(Boolean),
                })}
              >
                <option value="">No equipment</option>
                {items.map((i) => (
                  <option key={i.name} value={i.name} disabled={hero.equipment[1 - slot] === i.name}>{i.name}, level {i.level}</option>
                ))}
              </select>
            ))}
            {roster.pets.length > 0 && (
              <select aria-label={`${hero.name}'s pet`} value={hero.pet ?? ""} onChange={(e) => change(hero.name, { pet: e.target.value || null })}>
                <option value="">No pet</option>
                {roster.pets.map((p) => (
                  <option key={p.name} value={p.name} disabled={heroes.some((h) => h !== hero && h.pet === p.name)}>{p.name}, level {p.level}</option>
                ))}
              </select>
            )}
          </fieldset>
        );
      })}
    </section>
  );
}
