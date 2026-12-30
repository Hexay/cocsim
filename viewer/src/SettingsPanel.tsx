import { Icon } from "./Icon";
import type { Placeable, Settings } from "./api";
import { Stepper } from "./Stepper";
import { spaced } from "./village";

interface SettingsPanelProps {
  thing: Placeable;
  level: number;
  settings: Settings;
  onChange: (settings: Settings) => void;
}

/** The three modules every crafted defense has, in the game's order. */
const MODULES = ["Health", "Attack", "Effect"];
const NONE = "";

/** Where a building points, its spell or its crafted defense. */
export function SettingsPanel({ thing, level, settings, onChange }: SettingsPanelProps) {
  const { aim, weapon, crafted } = settings;
  const tops = thing.crafted.find((c) => c.name === crafted?.name)?.tops ?? [];
  const turn = (by: number) => onChange({ ...settings, aim: ((aim ?? 0) + by + 360) % 360 });
  return (
    <>
      {thing.cone !== null && (
        <div className="row">
          <button type="button" onClick={() => turn(-thing.turn)}><Icon name="replay" size={16} />Turn left</button>
          <button type="button" onClick={() => turn(thing.turn)}><Icon name="turnRight" size={16} />Turn right</button>
        </div>
      )}
      {thing.weapons.length > 0 && (
        <label>
          Spell
          <select value={weapon ?? NONE} onChange={(e) => onChange({ ...settings, weapon: e.target.value })}>
            {!weapon && <option value={NONE} disabled>Not known</option>}
            {thing.weapons.filter((w) => w.level <= level).map((w) => (
              <option key={w.name} value={w.name}>{spaced(w.name.replace("SpellTower", ""))}</option>
            ))}
          </select>
        </label>
      )}
      {thing.crafted.length > 0 && (
        <>
          <label>
            Crafted defense
            <select
              value={crafted?.name ?? NONE}
              onChange={(e) => {
                const made = thing.crafted.find((c) => c.name === e.target.value);
                if (made) onChange({ ...settings, crafted: { name: made.name, modules: made.tops.map((top, i) => Math.min(crafted?.modules[i] ?? top, top)) } });
              }}
            >
              {!crafted && <option value={NONE} disabled>None</option>}
              {thing.crafted.map((c) => <option key={c.name} value={c.name}>{spaced(c.name.replace(/^SD/, ""))}</option>)}
            </select>
          </label>
          {crafted && (
            <div className="modules">
              {crafted.modules.map((value, i) => (
                <Stepper
                  key={i} label={MODULES[i] ?? ""} value={value} max={tops[i] ?? 1}
                  onChange={(next) => onChange({ ...settings, crafted: { ...crafted, modules: crafted.modules.map((v, k) => (k === i ? next : v)) } })}
                />
              ))}
            </div>
          )}
        </>
      )}
    </>
  );
}
