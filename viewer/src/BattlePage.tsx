import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import type { Kind, Menu, Tap } from "./api";
import { Arena, type Shows } from "./Arena";
import { ArmyBar } from "./ArmyBar";
import { type Arriving, stillArriving } from "./arriving";
import { BattleActions } from "./BattleActions";
import { EditPanel } from "./EditPanel";
import { Loading } from "./Loading";
import { MindPanel } from "./MindPanel";
import { mindName } from "./minds";
import { TILE, momentAt } from "./playback";
import { PlayControls } from "./PlayControls";
import { onMap, openSpot, redGround } from "./redGround";
import { Timeline } from "./Timeline";
import type { CardDrag } from "./useCardDrag";
import { useClip } from "./useClip";
import { type Battle, RECORDED, firstSub, reach, type useGame } from "./useGame";
import type { TileAt } from "./useMapPointer";
import { useSounds } from "./useSounds";
import { useSpaceKey } from "./useSpaceKey";

interface BattlePageProps {
  menu: Menu;
  game: ReturnType<typeof useGame>;
  shows: Shows & { sound: boolean; thinking: boolean };
  top: ReactNode;
}

const FIRST_TROOP = 1;
const LANDING: readonly (Kind["method"] | undefined)[] = ["deploy", "hero", "redeploy"];
const AIMED = 0;

const caption = (b: Battle, sub: number) => {
  const frame = momentAt(b.frames, b.decisions, sub)?.frame;
  return `${b.layout.name}  ${"★".repeat(frame?.stars ?? 0)} ${frame?.percent ?? 0}%`;
};

export function BattlePage({ menu, game, shows, top }: BattlePageProps) {
  const [watched, setWatched] = useState<number | "chosen">("chosen");
  const [troop, setTroop] = useState(FIRST_TROOP);
  const [chosen, setChosen] = useState<number | null>(null);
  /** where the button is down for a troop */
  const [aimed, setAimed] = useState<Arriving | null>(null);
  const [refusedAt, setRefusedAt] = useState(-Infinity);
  const stage = useRef<HTMLElement>(null);
  const tiles = useRef<TileAt>(null);
  const { editing, state } = game;
  const [battle, rival] = state.type === "playing" ? [state.battle, state.rival] : [null, null];
  const beside = rival && rival !== battle ? rival : null;
  const sounds = useSounds(battle, game.sub, shows.art, shows.sound);
  const clip = useClip(stage, () => [
    ...(beside ? [caption(beside, game.rivalSub.current)] : []), ...(battle ? [caption(battle, game.sub.current)] : []),
  ], sounds);
  useEffect(() => setChosen(null), [editing]);
  useSpaceKey(game.toggle);

  const moment = battle && momentAt(battle.frames, battle.decisions, game.shownSub);
  const person = battle?.mind === "person";
  /** the bar keeps its shape through an attack, paused or not */
  const fought = person && !editing && battle.over === null;
  const thinking = shows.thinking && !person && !editing && battle?.mind !== RECORDED;
  const change = (taps: Tap[]) => void game.edit(taps);
  const add = (kind: number, where: [number, number] | null) => {
    if (battle) change([...battle.taps, { sub: Math.max(Math.round(game.sub.current), firstSub(battle)), kind, where, refused: null }]);
  };
  const methodOf = (kind: number) => battle?.layout.kinds[kind]?.method;
  const lands = (kind: number) =>
    (person || editing) && LANDING.includes(methodOf(kind)) && moment?.frame.over === null;
  const closed = battle?.layout.closed;
  const ground = useMemo(() => redGround(closed ?? []), [closed]);
  const coming = moment ? stillArriving(game.arriving, moment.frame.sub) : [];
  const left = moment?.frame.left.map((n, kind) => {
    const placed = coming.filter((a) => a.kind === kind).length;
    return placed && methodOf(kind) === "redeploy" ? 0 : Math.max(n - placed, 0);
  }) ?? [];
  const spotOf = (kind: number, x: number, y: number) => {
    const spot = lands(kind) && closed ? openSpot(closed, x, y) : onMap(x, y);
    return spot && ([Math.round(spot[0] * TILE), Math.round(spot[1] * TILE)] as [number, number]);
  };
  const aim = (kind: number, x: number, y: number) => {
    const spot = left[kind] ? spotOf(kind, x, y) : undefined;
    setAimed(spot ? { key: AIMED, kind, x: spot[0], y: spot[1], sub: null } : null);
    return spot !== undefined;
  };
  const place = (kind: number, x: number, y: number) => {
    setAimed(null);
    const spot = spotOf(kind, x, y);
    if (!spot) {
      if (lands(kind)) setRefusedAt(performance.now());
      game.refuse("tile");
    } else if (editing) add(kind, spot);
    else if (!left[kind]) game.refuse("army");
    else void game.tap(kind, ...spot);
  };
  const dragOf = (kind: number): CardDrag => ({
    move: (x, y) => {
      setTroop(kind);
      const at = tiles.current?.(x, y);
      if (at) return aim(kind, ...at);
      setAimed(null);
      return false;
    },
    drop: (x, y) => {
      const at = tiles.current?.(x, y);
      if (at) place(kind, ...at);
      else setAimed(null);
    },
    cancel: () => setAimed(null),
  });
  const last = battle ? reach(battle, rival) : 0;
  const seek = (to: number) => {
    game.setPlaying(false);
    game.seek(to);
  };
  const timeline = battle && <Timeline battle={battle} last={last} sub={game.shownSub} onSeek={seek} />;
  const actions = battle && <BattleActions menu={menu} battle={battle} game={game} clip={clip} beside={beside !== null} />;
  return (
    <>
      <section ref={stage} className={`stage ${beside ? "two" : ""}`}>
        {beside && (
          <Arena battle={beside} sub={game.rivalSub} shownSub={game.rivalSub.current} shows={shows} title="Before" thought={undefined} onTap={() => undefined} />
        )}
        {battle && (
          <Arena
            battle={battle} sub={game.sub} shownSub={game.shownSub} shows={shows} title={beside ? "Now" : undefined}
            thought={thinking ? watched : undefined} arriving={aimed ? [...game.arriving, aimed] : game.arriving}
            tiles={tiles} onTap={(x, y) => { if (person || editing) place(troop, x, y); }}
            onPress={person && !editing ? (x, y) => void aim(troop, x, y) : undefined} onLift={() => setAimed(null)}
            repeats={person && !editing && methodOf(troop) === "deploy" && (left[troop] ?? 0) > 0} red={lands(troop) ? { ground, refusedAt } : null}
            taps={editing ? { chosen, onChoose: setChosen, onChange: change } : undefined}
          />
        )}
        {state.type === "idle" && <p className="cover">Press Attack to pick a village and an army.</p>}
        {state.type === "loading" && <Loading text="Building the village" />}
        {state.type === "failed" && <p className="cover" role="alert">{state.error}</p>}
      </section>
      <div className="hud">
        {top}
        {battle && editing && (
          <EditPanel
            battle={battle} chosen={chosen} canUndo={game.canUndo} canRedo={game.canRedo} notice={game.notice}
            onChoose={setChosen} onChange={change} onSeek={seek}
            onUndo={game.undo} onRedo={game.redo} onDone={() => game.setEditing(false)}
          />
        )}
        {battle && moment && thinking && (
          <MindPanel layout={battle.layout} decision={moment.decision} mind={mindName(battle.mind)} watched={watched} onWatch={setWatched} />
        )}
        {battle && moment && (
          <div className={fought ? "dock player" : "dock player whole"}>
            <div className="above">
              {(fought || editing) && game.notice && <p className="toast" role="status">{game.notice}</p>}
              {fought && !game.playing && <div className="paused">{timeline}{actions}</div>}
            </div>
            <ArmyBar
              layout={battle.layout} frame={{ ...moment.frame, left }} coming={coming.map((a) => a.kind)} chosen={person || editing ? troop : null} anyAbility={editing}
              dragOf={dragOf} onChoose={setTroop} onAbility={(kind) => { if (editing) add(kind, null); else void game.tap(kind, 0, 0); }}
            />
            {!fought && !editing && actions}
            {!fought && timeline}
            <PlayControls
              playing={game.playing} ended={battle.over !== null && game.shownSub >= last} speed={game.speed}
              onToggle={game.toggle} onSpeed={game.setSpeed}
            />
          </div>
        )}
      </div>
    </>
  );
}
