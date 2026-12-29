import { useEffect, useMemo, useRef, useState } from "react";
import { type Menu, type Named, type Tap, replayUrl } from "./api";
import { Arena, type Shows } from "./Arena";
import { ArmyBar } from "./ArmyBar";
import { ClipButton } from "./ClipButton";
import { EditPanel } from "./EditPanel";
import { MindPanel } from "./MindPanel";
import { TILE, momentAt } from "./playback";
import { isOpen, redGround } from "./redGround";
import { MINDS, StartForm } from "./StartForm";
import { Timeline } from "./Timeline";
import { type Battle, RECORDED, firstSub, reach, type useGame } from "./useGame";
import { useSounds } from "./useSounds";

interface BattlePageProps {
  menu: Menu;
  game: ReturnType<typeof useGame>;
  shows: Shows;
  icons: Record<string, string>;
  sound: boolean;
  draft: Named | null;
  onMenu: (menu: Menu) => void;
}

const FIRST_TROOP = 1;

export function BattlePage({ menu, game, shows, icons, sound, draft, onMenu }: BattlePageProps) {
  const [watched, setWatched] = useState<number | "chosen">("chosen");
  const [troop, setTroop] = useState(FIRST_TROOP);
  const [chosen, setChosen] = useState<number | null>(null);
  const [refusedAt, setRefusedAt] = useState(-Infinity);
  const stage = useRef<HTMLElement>(null);
  const { editing, setEditing } = game;
  const [battle, rival] = game.state.type === "playing" ? [game.state.battle, game.state.rival] : [null, null];
  const sounds = useSounds(battle, game.sub, shows.art, sound);
  useEffect(() => setChosen(null), [editing]);

  const moment = battle && momentAt(battle.frames, battle.decisions, game.shownSub);
  const person = battle?.mind === "person";
  const minds = menu.minds.filter((m) => m !== "policy" || battle?.mind === "policy");
  const change = (taps: Tap[]) => void game.edit(taps);
  const add = (kind: number, where: [number, number] | null) => {
    if (battle) change([...battle.taps, { sub: Math.max(Math.round(game.sub.current), firstSub(battle)), kind, where, refused: null }]);
  };
  const { method } = battle?.layout.kinds[troop] ?? {};
  const placing = (person || editing) && (method === "deploy" || method === "hero") && moment?.frame.over === null
    && (moment.frame.left[troop] ?? 0) > 0;
  const closed = battle?.layout.closed;
  const ground = useMemo(() => redGround(closed ?? []), [closed]);
  const tap = (x: number, y: number) => {
    if (placing && closed && !isOpen(closed, x / TILE, y / TILE)) {
      setRefusedAt(performance.now());
      game.refuse("tile");
    } else if (editing) add(troop, [Math.round(x), Math.round(y)]);
    else if (person) void game.tap(troop, x, y);
  };
  const beside = rival && rival !== battle ? rival : null;
  const caption = (b: Battle, sub: number) => {
    const frame = momentAt(b.frames, b.decisions, sub)?.frame;
    return `${b.layout.name}  ${"★".repeat(frame?.stars ?? 0)} ${frame?.percent ?? 0}%`;
  };
  return (
    <>
      <section ref={stage} className={`stage ${beside ? "two" : ""}`}>
        {beside && (
          <Arena battle={beside} sub={game.rivalSub} shownSub={game.rivalSub.current} shows={shows} title="Before" thought={undefined} onTap={() => undefined} />
        )}
        {battle && (
          <Arena
            battle={battle} sub={game.sub} shownSub={game.shownSub} shows={shows} title={beside ? "Now" : undefined}
            thought={person || editing ? undefined : watched} onTap={tap} red={placing ? { ground, refusedAt } : null}
            taps={editing ? { chosen, onChoose: setChosen, onChange: change } : undefined}
          />
        )}
        {game.state.type === "loading" && <p className="cover">Building the village…</p>}
        {game.state.type === "failed" && <p className="cover">{game.state.error}</p>}
      </section>
      <aside>
        {battle && (
          <section>
            <h2>{editing ? "Change this attack" : "This battle"}</h2>
            <div className="row">
              {!editing && minds.filter((m) => m !== battle.mind || m === "person").map((m) => (
                <button key={m} type="button" onClick={() => game.takeOver(m)}>{m === "person" ? "Take over" : `Hand to ${(MINDS[m] ?? m).toLowerCase()}`}</button>
              ))}
              <button type="button" aria-pressed={editing} onClick={() => setEditing(!editing)}>{editing ? "Done" : "Change the attack"}</button>
              <button type="button" aria-pressed={rival !== null} onClick={() => game.compare(rival === null)}>
                {rival === null ? "Compare with the next battle" : beside ? "Stop comparing" : "Kept for comparing"}
              </button>
              {!editing && <ClipButton stage={stage} sounds={sounds} captions={() => [...(beside ? [caption(beside, game.rivalSub.current)] : []), caption(battle, game.sub.current)]} />}
              {!editing && <a href={replayUrl(battle.id)} download="battle.json">Save replay</a>}
            </div>
            {editing && (
              <EditPanel
                battle={battle} chosen={chosen} canUndo={game.canUndo} canRedo={game.canRedo} notice={game.notice}
                onChoose={setChosen} onChange={change} onSeek={(to) => { game.setPlaying(false); game.seek(to); }}
                onUndo={game.undo} onRedo={game.redo}
              />
            )}
          </section>
        )}
        {battle && moment && !person && !editing && battle.mind !== RECORDED && (
          <section>
            <h2>{MINDS[battle.mind] ?? battle.mind}</h2>
            <MindPanel layout={battle.layout} decision={moment.decision} mind={MINDS[battle.mind] ?? battle.mind} watched={watched} onWatch={setWatched} />
          </section>
        )}
        {!editing && (
          <StartForm
            menu={menu} icons={icons} draft={draft} onMenu={onMenu} onStart={(order) => void game.start(order)}
            onWatch={(name) => void game.watch(name)} onPlay={(name, replay) => void game.play(name, replay)}
          />
        )}
      </aside>
      {battle && moment && (
        <footer>
          <ArmyBar
            layout={battle.layout} icons={icons} frame={moment.frame} chosen={person || editing ? troop : null} anyAbility={editing}
            notice={game.notice} onChoose={setTroop} onAbility={(kind) => { if (editing) add(kind, null); else void game.tap(kind, 0, 0); }}
          />
          <Timeline
            battle={battle} last={reach(battle, rival)} sub={game.shownSub} playing={game.playing} speed={game.speed}
            onPlay={game.setPlaying} onSpeed={game.setSpeed} onSeek={game.seek}
          />
        </footer>
      )}
    </>
  );
}
