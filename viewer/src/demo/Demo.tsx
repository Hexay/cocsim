import { useEffect, useState } from "react";
import { type Menu, type Order, getMenu } from "../api";
import { BattlePage } from "../BattlePage";
import { Loading } from "../Loading";
import { useGame } from "../useGame";
import { type Shown, ViewMenu } from "../ViewMenu";
import { DemoSetup } from "./DemoSetup";
import { INSTALL } from "./links";

const FIRST_VIEW: Shown = { view: "isometric", hiddenThings: false, ranges: false, sound: false, thinking: false };

/** The battle screen on starter villages, without a server or the game's art. */
export function Demo() {
  const [menu, setMenu] = useState<Menu | null>(null);
  const [error, setError] = useState("");
  const [settingUp, setSettingUp] = useState(true);
  const [shown, setShown] = useState(FIRST_VIEW);
  const game = useGame();

  useEffect(() => {
    getMenu().then(setMenu).catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
  }, []);

  if (error) return <p className="cover" role="alert">The demo can't start: {error}</p>;
  if (!menu) return <Loading text="Loading" />;
  const start = (order: Order) => {
    void game.start(order);
    setSettingUp(false);
  };
  const setUp = () => {
    game.setPlaying(false);
    setSettingUp(true);
  };
  const top = (
    <nav className="top">
      <a href={INSTALL}>Install</a>
      <button type="button" className="main" onClick={setUp}>Attack</button>
      <ViewMenu shown={shown} first={FIRST_VIEW} building={false} hasSound={false} offer={null} onChange={setShown} />
    </nav>
  );
  return (
    <main>
      <BattlePage menu={menu} game={game} shows={{ ...shown, art: undefined }} top={top} />
      {settingUp && <DemoSetup menu={menu} onStart={start} onClose={() => setSettingUp(false)} />}
    </main>
  );
}
