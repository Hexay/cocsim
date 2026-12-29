import type { Menu, Named, VillageRef } from "./api";

export interface Picked {
  townHall: number;
  ref: VillageRef;
}

interface VillagePickerProps {
  menu: Menu;
  picked: Picked;
  /** the village being built, to choose it too */
  draft?: Named | null;
  /** offer an empty map */
  blank?: boolean;
  onPick: (picked: Picked) => void;
}

function keyOfRef(ref: VillageRef): string {
  return ref.type === "imported" ? `imported:${ref.index}` : ref.type === "own" ? `own:${ref.name}` : ref.type;
}

/** A Town Hall, and one of its villages. */
export function VillagePicker({ menu, picked, draft, blank, onPick }: VillagePickerProps) {
  const { townHall, ref } = picked;
  const names = menu.villages.find((v) => v.townHall === townHall)?.names ?? [];
  const own = menu.ownVillages.filter((v) => v.townHall === townHall);
  const current = draft?.base.town_hall === townHall ? draft : null;
  const pick = (key: string) => {
    const [type, rest] = [key.split(":")[0], key.slice(key.indexOf(":") + 1)];
    if (type === "imported") onPick({ townHall, ref: { type, townHall, index: Number(rest) } });
    else if (type === "own") onPick({ townHall, ref: { type, name: rest } });
    else if (type === "base" && current) onPick({ townHall, ref: { type, ...current } });
    else onPick({ townHall, ref: { type: type === "empty" ? "empty" : "starter", townHall } });
  };
  return (
    <div className="pair">
      <label>
        Village
        <select
          value={townHall}
          onChange={(e) => {
            const level = Number(e.target.value);
            const imported = menu.villages.some((v) => v.townHall === level && v.names.length > 0);
            onPick({ townHall: level, ref: imported ? { type: "imported", townHall: level, index: 0 } : { type: "starter", townHall: level } });
          }}
        >
          {menu.rosters.map((r) => <option key={r.townHall} value={r.townHall}>Town Hall {r.townHall}</option>)}
        </select>
      </label>
      <label>
        Base
        <select value={keyOfRef(ref)} onChange={(e) => pick(e.target.value)}>
          {current && <option value="base">{current.name} (open in the editor)</option>}
          <option value="starter">Starter village</option>
          {blank && <option value="empty">Only a Town Hall</option>}
          {own.length > 0 && <optgroup label="Yours">{own.map((v) => <option key={v.name} value={`own:${v.name}`}>{v.name}</option>)}</optgroup>}
          {names.length > 0 && (
            <optgroup label="Imported">{names.map((name, i) => <option key={i} value={`imported:${i}`}>{i + 1}. {name}</option>)}</optgroup>
          )}
        </select>
      </label>
    </div>
  );
}
