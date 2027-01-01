import { useState } from "react";
import type { Menu, Order } from "../api";
import { ArmyStrip } from "../ArmyStrip";
import { NO_ARMY } from "../army";
import { MINDS } from "../minds";
import { Option } from "../Option";
import { SetupCard } from "../SetupCard";
import { Window } from "../Window";
import { HallPreview } from "./HallPreview";
import { INSTALL, POLICY } from "./links";

interface DemoSetupProps {
  menu: Menu;
  onStart: (order: Order) => void;
  onClose: () => void;
}

const FIRST_HALL = 9;

/** A Town Hall and who attacks it; the village and the army come with it. */
export function DemoSetup({ menu, onStart, onClose }: DemoSetupProps) {
  const [townHall, setTownHall] = useState(FIRST_HALL);
  const [mind, setMind] = useState("person");
  const choice = menu.rosters.find((r) => r.townHall === townHall)?.suggested ?? NO_ARMY;
  const order: Order = { village: { type: "starter", townHall }, attacker: townHall, choice, mind, seed: 1 };
  return (
    <Window
      title="Attack" onClose={onClose}
      foot={<button type="button" className="main big" onClick={() => onStart(order)}>{mind === "person" ? "Attack" : "Start battle"}</button>}
    >
      <label className="row">
        Town Hall
        <select aria-label="Town Hall" value={townHall} onChange={(e) => setTownHall(Number(e.target.value))}>
          {menu.rosters.map((r) => <option key={r.townHall} value={r.townHall}>{r.townHall}</option>)}
        </select>
      </label>
      <div className="setup">
        <SetupCard title="Village"><HallPreview townHall={townHall} /></SetupCard>
        <SetupCard title="Army"><ArmyStrip choice={choice} /></SetupCard>
        <SetupCard title="Who attacks">
          {menu.minds.map((m) => <Option key={m} title={MINDS[m]!.name} text={MINDS[m]!.text} pressed={mind === m} onClick={() => setMind(m)} />)}
        </SetupCard>
      </div>
      <p>
        This demo draws simple shapes. <a href={INSTALL}>Install cocsim</a> for the game's own look, your own villages and armies, and replays.
      </p>
      <p>
        <small>
          This material is unofficial and is not endorsed by Supercell. For more information see{" "}
          <a href={POLICY}>Supercell's Fan Content Policy</a>.
        </small>
      </p>
    </Window>
  );
}
