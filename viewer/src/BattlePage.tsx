import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import type { Menu, Tap } from "./api";
import { Arena, type Shows } from "./Arena";
import { ArmyBar } from "./ArmyBar";
import { BattleActions } from "./BattleActions";
import { EditPanel } from "./EditPanel";
import { MindPanel } from "./MindPanel";
import { mindName } from "./minds";
import { TILE, momentAt } from "./playback";
import { isOpen, redGround } from "./redGround";
import { Timeline } from "./Timeline";
import { useClip } from "./useClip";
import { type Battle, RECORDED, firstSub, reach, type useGame } from "./useGame";
import { useSounds } from "./useSounds";

interface BattlePageProps {
  menu: Menu;
  game: ReturnType<typeof useGame>;
  shows: Shows & { sound: boolean; thinking: boolean };
  top: ReactNode;
}

const FIRST_TROOP = 1;

const caption = (b: Battle, sub: number) => {
  const frame = momentAt(b.frames, b.decisions, sub)?.frame;
  return `${b.layout.name}  ${"★".repeat(frame?.stars ?? 0)} ${frame?.percent ?? 0}%`;
};

export function BattlePage({ menu, game, shows, top }: BattlePageProps) {
  const [watched, setWatched] = useState<number | "chosen">("chosen");
  const [troop, setTroop] = useState(FIRST_TROOP);
  const [chosen, setChosen] = useState<number | null>(null);
  const [refusedAt, setRefusedAt] = useState(-Infinity);
  const stage = useRef<HTMLElement>(null);
  const { editing, state } = game;
  const [battle, rival] = state.type === "playing" ? [state.battle, state.rival] : [null, null];
  const beside = rival && rival !== battle ? rival : null;
  const sounds = useSounds(battle, game.sub, shows.art, shows.sound);
  const clip = useClip(stage, () => [
    ...(beside ? [caption(beside, game.rivalSub.current)] : []), ...(battle ? [caption(battle, game.sub.current)] : []),
  ], sounds);
  useEffect(() => setChosen(null), [editing]);

  const moment = battle && momentAt(battle.frames, battle.decisions, game.shownSub);
  const person = battle?.mind === "person";
  const live = person && game.playing && battle.over === null;
  const thinking = shows.thinking && !person && !editing && battle?.mind !== RECORDED;
  const change = (taps: Tap[]) => void game.edit(taps);
  const add = (kind: number, where: [number, number] | null) => {
    if (battle) change([...battle.taps, { sub: Math.max(Math.round(game.sub.current), firstSub(battle)), kind, where, refused: null }]);
  };
  const { method } = battle?.layout.kinds[troop] ?? {};
  const placing = (person || editing) && (method === "deploy" || method === "hero") && moment?.frame.over === null;
  const closed = battle?.layout.closed;
  const ground = useMemo(() => redGround(closed ?? []), [closed]);
  const tap = (x: number, y: number) => {
    if (placing && closed && !isOpen(closed, x / TILE, y / TILE)) {
      setRefusedAt(performance.now());
      game.refuse("tile");
    } else if (editing) add(troop, [Math.round(x), Math.round(y)]);
    else if (person) void game.tap(troop, x, y);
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
            thought={thinking ? watched : undefined} onTap={tap} red={placing ? { ground, refusedAt } : null}
            taps={editing ? { chosen, onChoose: setChosen, onChange: change } : undefined}
          />
        )}
        {state.type === "idle" && <p className="cover">Press Attack to pick a village and an army.</p>}
        {state.type === "loading" && <p className="cover">Building the village…</p>}
        {state.type === "failed" && <p className="cover" role="alert">{state.error}</p>}
      </section>
      <div className="hud">
        {top}
        {battle && editing && (
          <EditPanel
            battle={battle} chosen={chosen} canUndo={game.canUndo} canRedo={game.canRedo} notice={game.notice}
            onChoose={setChosen} onChange={change} onSeek={(to) => { game.setPlaying(false); game.seek(to); }}
            onUndo={game.undo} onRedo={game.redo} onDone={() => game.setEditing(false)}
          />
        )}
        {battle && moment && thinking && (
          <MindPanel layout={battle.layout} decision={moment.decision} mind={mindName(battle.mind)} watched={watched} onWatch={setWatched} />
        )}
        {battle && moment && (
          <div className={live ? "dock player" : "dock player whole"}>
            {(live || editing) && game.notice && <p className="toast" role="status">{game.notice}</p>}
            <ArmyBar
              layout={battle.layout} frame={moment.frame} chosen={person || editing ? troop : null} anyAbility={editing}
              onChoose={setTroop} onAbility={(kind) => { if (editing) add(kind, null); else void game.tap(kind, 0, 0); }}
            />
            {!live && !editing && <BattleActions menu={menu} battle={battle} game={game} clip={clip} beside={beside !== null} />}
            <Timeline
              battle={battle} last={reach(battle, rival)} sub={game.shownSub} playing={game.playing} speed={game.speed} live={live}
              onPlay={game.setPlaying} onSpeed={game.setSpeed} onSeek={game.seek}
            />
          </div>
        )}
      </div>
    </>
  );
}
