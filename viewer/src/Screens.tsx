import { type ReactNode, useState } from "react";
import type { Menu } from "./api";
import type { Art } from "./art";
import { BattlePage } from "./BattlePage";
import { SetupWindow } from "./SetupWindow";
import { TopBar } from "./TopBar";
import { useGame } from "./useGame";
import { useSetup } from "./useSetup";
import { useVillage } from "./useVillage";
import { toBase } from "./village";
import { VillagePage } from "./VillagePage";
import { type Shown, ViewMenu } from "./ViewMenu";

interface ScreensProps {
  menu: Menu;
  art: Art | undefined;
  /** the download of the game's art */
  offer: ReactNode;
  onMenu: (menu: Menu) => void;
}

const FIRST_VIEW: Shown = { view: "isometric", hiddenThings: false, ranges: false, sound: true, thinking: false };

export function Screens({ menu, art, offer, onMenu }: ScreensProps) {
  const [page, setPage] = useState<"battle" | "village">("battle");
  const [settingUp, setSettingUp] = useState(true);
  const [shown, setShown] = useState(FIRST_VIEW);
  const game = useGame();
  const state = useVillage();
  const setup = useSetup(menu);
  const building = page === "village";

  const attack = () => {
    game.setPlaying(false);
    if (building && state.village) setup.target({ name: state.name.trim() || "Your village", base: toBase(state.village) });
    setSettingUp(true);
  };
  const go = (to: typeof page) => {
    game.setPlaying(false);
    setSettingUp(false);
    setPage(to);
  };
  const play = (started: Promise<void>) => {
    void started;
    setSettingUp(false);
    setPage("battle");
  };
  const top = (
    <TopBar building={building} hasBattle={game.state.type !== "idle"} onAttack={attack} onGo={go}>
      <ViewMenu shown={shown} first={FIRST_VIEW} building={building} hasSound={art !== undefined} offer={offer} onChange={setShown} />
    </TopBar>
  );
  const shows = { ...shown, art };
  return (
    <main>
      {building
        ? <VillagePage menu={menu} state={state} shows={shows} top={top} onMenu={onMenu} />
        : <BattlePage menu={menu} game={game} shows={shows} top={top} />}
      {settingUp && (
        <SetupWindow
          menu={menu} setup={setup} offer={offer} onMenu={onMenu} onClose={() => setSettingUp(false)}
          onStart={() => play(game.start(setup.order))} onWatch={(name) => play(game.watch(name))} onPlay={(name, replay) => play(game.play(name, replay))}
          onBuild={() => { void state.open(setup.picked.ref); go("village"); }}
        />
      )}
    </main>
  );
}
