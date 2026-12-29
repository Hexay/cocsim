import { useState } from "react";
import type { Choice, Menu, Named, Order } from "./api";
import { ArmyPicker } from "./ArmyPicker";
import { ArmyShelf } from "./ArmyShelf";
import { type Picked, VillagePicker } from "./VillagePicker";

interface StartFormProps {
  menu: Menu;
  icons: Record<string, string>;
  /** the village from the editor */
  draft: Named | null;
  onStart: (order: Order) => void;
  onWatch: (name: string) => void;
  onPlay: (name: string, replay: unknown) => void;
  onMenu: (menu: Menu) => void;
}

export const MINDS: Record<string, string> = {
  policy: "Trained policy", auto: "Automatic attacker", person: "You", recorded: "Recorded attacker",
};
const POLICY = "policy";
const NOTHING = { units: {}, sieges: {}, spells: {} };
const EMPTY: Choice = { ...NOTHING, heroes: [], castle: NOTHING };

function firstPick(menu: Menu, draft: Named | null): Picked {
  if (draft) return { townHall: draft.base.town_hall, ref: { type: "base", ...draft } };
  const townHall = menu.villages[Math.floor(menu.villages.length / 2)]?.townHall;
  return townHall === undefined ? { townHall: 9, ref: { type: "starter", townHall: 9 } } : { townHall, ref: { type: "imported", townHall, index: 0 } };
}

export function StartForm({ menu, icons, draft, onStart, onWatch, onPlay, onMenu }: StartFormProps) {
  const [recorded, setRecorded] = useState(false);
  const [replay, setReplay] = useState(menu.replays[0]?.name ?? "");
  const [picked, setPicked] = useState(() => firstPick(menu, draft));
  const [attacker, setAttacker] = useState(picked.townHall);
  const roster = menu.rosters.find((r) => r.townHall === attacker);
  const [choice, setChoice] = useState(roster?.suggested ?? EMPTY);
  const [mind, setMind] = useState(menu.minds[0] ?? "person");
  const [seed, setSeed] = useState(1);
  const [error, setError] = useState("");

  const attackFrom = (level: number) => {
    setAttacker(level);
    setChoice(menu.rosters.find((r) => r.townHall === level)?.suggested ?? EMPTY);
  };
  const read = async (file: File) => {
    try {
      onPlay(file.name.replace(/\.json$/, ""), JSON.parse(await file.text()));
      setError("");
    } catch {
      setError(`${file.name} is not a saved replay.`);
    }
  };
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (recorded) onWatch(replay);
        else onStart({ village: picked.ref, attacker, choice, mind, seed });
      }}
    >
      <div className="tabs">
        <button type="button" aria-pressed={!recorded} onClick={() => setRecorded(false)}>Attack a village</button>
        <button type="button" aria-pressed={recorded} onClick={() => setRecorded(true)}>Watch a real battle</button>
      </div>
      {recorded ? (
        <>
          {menu.replays.length > 0 && (
            <label>
              Battle
              <select value={replay} onChange={(e) => setReplay(e.target.value)}>
                {menu.replays.map((r) => (
                  <option key={r.name} value={r.name}>Town Hall {r.attacker} attacks {r.defender} ({r.name})</option>
                ))}
              </select>
            </label>
          )}
          <label className="file">
            Open a saved replay
            <input type="file" accept=".json" onChange={(e) => { if (e.target.files?.[0]) void read(e.target.files[0]); e.target.value = ""; }} />
          </label>
          {error && <p role="alert">{error}</p>}
        </>
      ) : (
        <>
          <VillagePicker
            menu={menu} picked={picked} draft={draft}
            onPick={(next) => { setPicked(next); if (next.townHall !== picked.townHall) attackFrom(next.townHall); }}
          />
          <label>
            Attacker
            <select value={mind} onChange={(e) => setMind(e.target.value)}>
              {menu.minds.map((m) => <option key={m} value={m} disabled={m === POLICY && picked.townHall !== 9}>{MINDS[m] ?? m}</option>)}
            </select>
          </label>
          {mind !== POLICY && roster && (
            <>
              <label>
                Attacks from
                <select value={attacker} onChange={(e) => attackFrom(Number(e.target.value))}>
                  {menu.rosters.map((r) => <option key={r.townHall} value={r.townHall}>Town Hall {r.townHall}</option>)}
                </select>
              </label>
              <ArmyShelf key={attacker} menu={menu} roster={roster} choice={choice} onChange={setChoice} onMenu={onMenu} />
              <ArmyPicker roster={roster} choice={choice} icons={icons} onChange={setChoice} />
            </>
          )}
          <label>
            Seed
            <input type="number" min={0} max={2_000_000_000} value={seed} onChange={(e) => setSeed(Number(e.target.value))} />
          </label>
        </>
      )}
      {(!recorded || menu.replays.length > 0) && <button type="submit">{recorded ? "Watch battle" : "Start battle"}</button>}
    </form>
  );
}
