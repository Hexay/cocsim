import { useState } from "react";
import type { Choice, Menu, Order } from "./api";
import { ArmyPicker } from "./ArmyPicker";

interface StartFormProps {
  menu: Menu;
  icons: Record<string, string>;
  onStart: (order: Order) => void;
  onWatch: (name: string) => void;
}

export const MINDS: Record<string, string> = {
  policy: "Trained policy", auto: "Automatic attacker", person: "You", recorded: "Recorded attacker",
};
const POLICY = "policy";
const EMPTY: Choice = { units: {}, sieges: {}, spells: {}, heroes: [] };

export function StartForm({ menu, icons, onStart, onWatch }: StartFormProps) {
  const [recorded, setRecorded] = useState(false);
  const [replay, setReplay] = useState(menu.replays[0]?.name ?? "");
  const [townHall, setTownHall] = useState(menu.villages[Math.floor(menu.villages.length / 2)]?.townHall ?? 1);
  const [index, setIndex] = useState(0);
  const [attacker, setAttacker] = useState(townHall);
  const roster = menu.rosters.find((r) => r.townHall === attacker);
  const [choice, setChoice] = useState(roster?.suggested ?? EMPTY);
  const [mind, setMind] = useState(menu.minds[0] ?? "person");
  const [seed, setSeed] = useState(1);
  const villages = menu.villages.find((v) => v.townHall === townHall)?.names ?? [];
  const armies = menu.replays.filter((r) => r.attacker === attacker);

  const attackFrom = (level: number) => {
    setAttacker(level);
    setChoice(menu.rosters.find((r) => r.townHall === level)?.suggested ?? EMPTY);
  };
  const levels = (from: number[]) => from.map((n) => <option key={n} value={n}>Town Hall {n}</option>);
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        if (recorded) onWatch(replay);
        else onStart({ townHall, index, attacker, choice, mind, seed });
      }}
    >
      {menu.replays.length > 0 && (
        <div className="tabs">
          <button type="button" aria-pressed={!recorded} onClick={() => setRecorded(false)}>Attack a village</button>
          <button type="button" aria-pressed={recorded} onClick={() => setRecorded(true)}>Watch a real battle</button>
        </div>
      )}
      {recorded ? (
        <label>
          Battle
          <select value={replay} onChange={(e) => setReplay(e.target.value)}>
            {menu.replays.map((r) => (
              <option key={r.name} value={r.name}>Town Hall {r.attacker} attacks {r.defender} ({r.name})</option>
            ))}
          </select>
        </label>
      ) : (
        <>
          <div className="pair">
            <label>
              Village
              <select value={townHall} onChange={(e) => { setTownHall(Number(e.target.value)); setIndex(0); attackFrom(Number(e.target.value)); }}>
                {levels(menu.villages.map((v) => v.townHall))}
              </select>
            </label>
            <label>
              Base
              <select value={index} onChange={(e) => setIndex(Number(e.target.value))}>
                {villages.map((name, i) => <option key={i} value={i}>{i + 1}. {name}</option>)}
              </select>
            </label>
          </div>
          <label>
            Attacker
            <select value={mind} onChange={(e) => setMind(e.target.value)}>
              {menu.minds.map((m) => <option key={m} value={m} disabled={m === POLICY && townHall !== 9}>{MINDS[m] ?? m}</option>)}
            </select>
          </label>
          {mind !== POLICY && roster && (
            <>
              <div className="pair">
                <label>
                  Attacks from
                  <select value={attacker} onChange={(e) => attackFrom(Number(e.target.value))}>
                    {levels(menu.rosters.map((r) => r.townHall))}
                  </select>
                </label>
                <label>
                  Army
                  <select value="" onChange={(e) => setChoice(armies.find((r) => r.name === e.target.value)?.choice ?? roster.suggested)}>
                    <option value="" disabled>Fill in…</option>
                    <option value="suggested">Suggested army</option>
                    {armies.map((r) => <option key={r.name} value={r.name}>As in {r.name}</option>)}
                  </select>
                </label>
              </div>
              <ArmyPicker roster={roster} choice={choice} icons={icons} onChange={setChoice} />
            </>
          )}
          <label>
            Seed
            <input type="number" min={0} max={2_000_000_000} value={seed} onChange={(e) => setSeed(Number(e.target.value))} />
          </label>
        </>
      )}
      <button type="submit">{recorded ? "Watch battle" : "Start battle"}</button>
    </form>
  );
}
