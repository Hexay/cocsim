import { useEffect, useState } from "react";
import { type Menu, getMenu, replayUrl } from "./api";
import { ArmyBar } from "./ArmyBar";
import { type Art, loadArt } from "./art";
import { Field } from "./Field";
import { MindPanel } from "./MindPanel";
import { clockText, momentAt } from "./playback";
import type { View } from "./projection";
import { drawIcons } from "./sprite";
import { MINDS, StartForm } from "./StartForm";
import { Timeline } from "./Timeline";
import { RECORDED, useGame } from "./useGame";
import { useSounds } from "./useSounds";

const FIRST_TROOP = 1;
const ICON = 112;

export function App() {
  const [menu, setMenu] = useState<Menu | null>(null);
  const [error, setError] = useState("");
  const [view, setView] = useState<View>("isometric");
  const [hiddenThings, setHiddenThings] = useState(false);
  const [ranges, setRanges] = useState(false);
  const [watched, setWatched] = useState<number | "chosen">("chosen");
  const [troop, setTroop] = useState(FIRST_TROOP);
  const [art, setArt] = useState<Art>();
  const [icons, setIcons] = useState<Record<string, string>>({});
  const [sound, setSound] = useState(true);
  const game = useGame();
  const { start, watch } = game;

  useEffect(() => {
    getMenu().then((m) => {
      setMenu(m);
      const [replay, village] = [m.replays[0], m.villages[0]];
      const roster = m.rosters.find((r) => r.townHall === village?.townHall);
      if (replay) void watch(replay.name);
      else if (village && roster) {
        const { townHall, suggested } = roster;
        void start({ townHall, index: 0, attacker: townHall, choice: suggested, mind: m.minds[0] ?? "person", seed: 1 });
      }
    }).catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
  }, [start, watch]);

  useEffect(() => {
    loadArt().then(async (loaded) => {
      setArt(loaded);
      if (loaded) setIcons(drawIcons(await loaded.load("icons", "icons"), loaded.atlas, ICON));
    }).catch((e: unknown) => console.error("The art can't be used:", e));
  }, []);

  const battle = game.state.type === "playing" ? game.state.battle : null;
  useSounds(battle, game.sub, art, sound);
  const moment = battle && momentAt(battle.frames, battle.decisions, game.shownSub);
  const person = battle?.mind === "person";
  const minds = menu?.minds.filter((m) => m !== "policy" || battle?.mind === "policy") ?? [];
  return (
    <main>
      <section className="stage">
        {battle && (
          <Field
            battle={battle}
            sub={game.sub}
            view={view}
            art={art}
            thought={person ? undefined : watched}
            hiddenThings={hiddenThings}
            ranges={ranges}
            onTap={(x, y) => { if (person) void game.tap(troop, x, y); }}
          />
        )}
        {game.state.type === "loading" && !error && <p className="cover">Building the village…</p>}
        {game.state.type === "failed" && <p className="cover">{game.state.error}</p>}
        {error && <p className="cover">Can't reach the viewer's server: {error}</p>}
        {menu?.villages.length === 0 && !battle && <p className="cover">No villages yet. docs/viewer.md says how to import them.</p>}
        {moment && (
          <div className="score">
            <strong aria-label={`${moment.frame.stars} stars`}>{"★".repeat(moment.frame.stars)}<s>{"★".repeat(3 - moment.frame.stars)}</s></strong>
            <span>{moment.frame.percent}%</span>
            <span>{moment.frame.timeLeft === null ? "Not started" : `${clockText(moment.frame.timeLeft)} left`}</span>
          </div>
        )}
      </section>
      <aside>
        <h1>cocsim viewer</h1>
        {menu && <StartForm menu={menu} icons={icons} onStart={(order) => void start(order)} onWatch={(name) => void watch(name)} />}
        <fieldset className="switches">
          <legend>Show</legend>
          <label><input type="checkbox" checked={view === "top"} onChange={(e) => setView(e.target.checked ? "top" : "isometric")} /> From above</label>
          <label><input type="checkbox" checked={ranges} onChange={(e) => setRanges(e.target.checked)} /> Anti-air ranges</label>
          <label><input type="checkbox" checked={hiddenThings} onChange={(e) => setHiddenThings(e.target.checked)} /> Hidden traps and Teslas</label>
          {art && <label><input type="checkbox" checked={sound} onChange={(e) => setSound(e.target.checked)} /> Sound</label>}
        </fieldset>
        {battle && moment && !person && battle.mind !== RECORDED && (
          <section>
            <h2>{MINDS[battle.mind] ?? battle.mind}</h2>
            <MindPanel layout={battle.layout} decision={moment.decision} mind={MINDS[battle.mind] ?? battle.mind} watched={watched} onWatch={setWatched} />
          </section>
        )}
        {battle && (
          <section>
            <h2>From this moment</h2>
            <div className="row">
              {minds.filter((m) => m !== battle.mind || m === "person").map((m) => (
                <button key={m} type="button" onClick={() => game.takeOver(m)}>{m === "person" ? "Take over" : `Hand to ${(MINDS[m] ?? m).toLowerCase()}`}</button>
              ))}
              <a href={replayUrl(battle.id)} download="battle.json">Save replay</a>
            </div>
          </section>
        )}
      </aside>
      {battle && moment && (
        <footer>
          <ArmyBar
            layout={battle.layout}
            icons={icons}
            frame={moment.frame}
            chosen={person ? troop : null}
            notice={game.notice}
            onChoose={setTroop}
            onAbility={(kind) => void game.tap(kind, 0, 0)}
          />
          <Timeline
            battle={battle}
            sub={game.shownSub}
            playing={game.playing}
            speed={game.speed}
            onPlay={game.setPlaying}
            onSpeed={game.setSpeed}
            onSeek={game.seek}
          />
        </footer>
      )}
    </main>
  );
}
