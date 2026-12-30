import { type ReactNode, useState } from "react";
import type { Menu } from "./api";
import { fill, stranded } from "./army";
import { ArmyStrip } from "./ArmyStrip";
import { ArmyWindow } from "./ArmyWindow";
import { basesOf, keyOfRef } from "./bases";
import { BattleLog } from "./BattleLog";
import { MINDS, POLICY, POLICY_HALL } from "./minds";
import { Option } from "./Option";
import { SetupCard } from "./SetupCard";
import { Tabs } from "./Tabs";
import type { Setup } from "./useSetup";
import { VillagePreview } from "./VillagePreview";
import { VillageWindow } from "./VillageWindow";
import { Window } from "./Window";

interface SetupWindowProps {
  menu: Menu;
  setup: Setup;
  /** the download of the game's art */
  offer: ReactNode;
  onMenu: (menu: Menu) => void;
  onStart: () => void;
  onWatch: (name: string) => void;
  onPlay: (name: string, replay: unknown) => void;
  /** opens the chosen village to change it */
  onBuild: () => void;
  onClose: () => void;
}

const ORDER = ["person", "auto", POLICY];
const TABS = [{ key: "attack", title: "Attack a village" }, { key: "watch", title: "Watch a real battle" }] as const;

/** Everything a battle needs, on three cards. */
export function SetupWindow({ menu, setup, offer, onMenu, onStart, onWatch, onPlay, onBuild, onClose }: SetupWindowProps) {
  const [tab, setTab] = useState<(typeof TABS)[number]["key"]>("attack");
  const [changing, setChanging] = useState<"village" | "army" | null>(null);
  const { picked, choice, mind, attacker, seed } = setup;
  const roster = menu.rosters.find((r) => r.townHall === attacker);
  const base = basesOf(menu, picked.townHall, setup.draft).find((b) => b.key === keyOfRef(picked.ref));
  const own = mind !== POLICY && roster;
  return (
    <Window
      title="Attack" onClose={onClose}
      foot={tab === "attack" && <button type="button" className="main big" onClick={onStart}>{mind === "person" ? "Attack" : "Start battle"}</button>}
    >
      <Tabs tabs={TABS} chosen={tab} onChoose={setTab} />
      {offer}
      {tab === "watch" ? <BattleLog replays={menu.replays} onWatch={onWatch} onPlay={onPlay} /> : (
        <>
          <div className="setup">
            <SetupCard title="Village" name={`Town Hall ${picked.townHall}: ${base?.name ?? "village"}`} onChange={() => setChanging("village")} extra={<button type="button" onClick={onBuild}>Edit</button>}>
              <VillagePreview village={picked.ref} townHall={picked.townHall} />
            </SetupCard>
            <SetupCard
              title="Army" onChange={own ? () => setChanging("army") : undefined}
              name={own ? `Troops ${fill(own, choice, "units")}, spells ${fill(own, choice, "spells")}` : "The policy brings its own army."}
            >
              {own && <ArmyStrip choice={choice} />}
              {own && stranded(choice) && <p role="alert">Clan Castle troops need a siege machine.</p>}
            </SetupCard>
            <SetupCard title="Who attacks">
              {ORDER.filter((m) => menu.minds.includes(m)).map((m) => (
                <Option
                  key={m} title={MINDS[m]!.name} text={MINDS[m]!.text} pressed={mind === m} disabled={m === POLICY && picked.townHall !== POLICY_HALL}
                  onClick={() => setup.setMind(m)}
                />
              ))}
            </SetupCard>
          </div>
          <details>
            <summary>More{seed !== 1 && <i className="dot" aria-label="changed" />}</summary>
            <label className="seed">
              Luck number
              <input type="number" min={0} max={2_000_000_000} value={seed} onChange={(e) => setup.setSeed(Number(e.target.value))} />
              <small>The same number and the same attack give exactly the same battle.</small>
            </label>
          </details>
        </>
      )}
      {changing === "village" && (
        <VillageWindow
          title="Choose a village" action="Choose" menu={menu} first={picked} draft={setup.draft} onClose={() => setChanging(null)}
          onChoose={(next) => { setup.pick(next); setChanging(null); }}
        />
      )}
      {changing === "army" && roster && (
        <ArmyWindow
          menu={menu} roster={roster} choice={choice} onMenu={onMenu} onChange={setup.setChoice} onTownHall={setup.attackFrom} onClose={() => setChanging(null)}
        />
      )}
    </Window>
  );
}
