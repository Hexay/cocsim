import { useEffect, useState } from "react";
import { type Menu, type Named, getMenu } from "./api";
import type { Shows } from "./Arena";
import { loadArt } from "./art";
import { BattlePage } from "./BattlePage";
import { drawIcons } from "./sprite";
import { useGame } from "./useGame";
import { useVillage } from "./useVillage";
import { VillagePage } from "./VillagePage";

const ICON = 112;
const FIRST_TOWN_HALL = 9;

export function App() {
  const [menu, setMenu] = useState<Menu | null>(null);
  const [error, setError] = useState("");
  const [page, setPage] = useState<"battle" | "village">("battle");
  const [shows, setShows] = useState<Shows>({ view: "isometric", art: undefined, hiddenThings: false, ranges: false });
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [sound, setSound] = useState(true);
  const [draft, setDraft] = useState<Named | null>(null);
  const game = useGame();
  const village = useVillage();
  const { start, watch } = game;

  useEffect(() => {
    getMenu().then((m) => {
      setMenu(m);
      const [replay, roster] = [m.replays[0], m.rosters.find((r) => r.townHall === FIRST_TOWN_HALL)];
      if (replay) void watch(replay.name);
      else if (roster) {
        const { townHall, suggested } = roster;
        void start({ village: { type: "starter", townHall }, attacker: townHall, choice: suggested, mind: "auto", seed: 1 });
      }
    }).catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
  }, [start, watch]);

  useEffect(() => {
    loadArt().then(async (art) => {
      setShows((s) => ({ ...s, art }));
      if (art) setIcons(drawIcons(await art.load("icons", "icons"), art.atlas, ICON));
    }).catch((e: unknown) => console.error("The art can't be used:", e));
  }, []);

  const go = (to: typeof page) => {
    game.setPlaying(false);
    setPage(to);
  };
  const show = (more: Partial<Shows>) => setShows((s) => ({ ...s, ...more }));
  return (
    <main>
      <nav>
        <h1>cocsim</h1>
        <button type="button" aria-pressed={page === "battle"} onClick={() => go("battle")}>Battles</button>
        <button type="button" aria-pressed={page === "village"} onClick={() => go("village")}>Village editor</button>
        <fieldset className="switches">
          <legend>Show</legend>
          <label><input type="checkbox" checked={shows.view === "top"} onChange={(e) => show({ view: e.target.checked ? "top" : "isometric" })} /> From above</label>
          <label><input type="checkbox" checked={shows.ranges} onChange={(e) => show({ ranges: e.target.checked })} /> Anti-air ranges</label>
          {page === "battle" && (
            <label><input type="checkbox" checked={shows.hiddenThings} onChange={(e) => show({ hiddenThings: e.target.checked })} /> Hidden traps and Teslas</label>
          )}
          {shows.art && page === "battle" && <label><input type="checkbox" checked={sound} onChange={(e) => setSound(e.target.checked)} /> Sound</label>}
        </fieldset>
      </nav>
      {error && <p className="cover">Can't reach the viewer's server: {error}</p>}
      {menu && page === "battle" && (
        <BattlePage menu={menu} game={game} shows={shows} icons={icons} sound={sound} draft={draft} onMenu={setMenu} />
      )}
      {menu && page === "village" && (
        <VillagePage
          menu={menu} state={village} shows={shows} icons={icons} onMenu={setMenu}
          onAttack={(attacked) => { setDraft(attacked); go("battle"); }}
        />
      )}
    </main>
  );
}
