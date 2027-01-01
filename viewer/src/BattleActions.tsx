import { type Menu, replayUrl } from "./api";
import { MINDS, POLICY } from "./minds";
import { Option } from "./Option";
import { Popover } from "./Popover";
import type { Clip } from "./useClip";
import { type Battle, firstSub, type useGame } from "./useGame";

interface BattleActionsProps {
  menu: Menu;
  battle: Battle;
  game: ReturnType<typeof useGame>;
  clip: Clip;
  /** another battle is on screen too */
  beside: boolean;
}

/** What can be done with a battle that is being watched. */
export function BattleActions({ menu, battle, game, clip, beside }: BattleActionsProps) {
  const others = menu.minds.filter((m) => m !== "person" && (m !== POLICY || battle.mind === POLICY));
  const kept = game.state.type === "playing" && game.state.rival !== null;
  const replay = replayUrl(battle.id);
  return (
    <div className="actions">
      <Popover up label="Try something different">
        {(close) => (
          <>
            <Option title="Take over" text="You play on from this moment." onClick={() => { close(); game.takeOver("person"); }} />
            {others.map((m) => (
              <Option
                key={m} title={`Hand to ${(MINDS[m]?.name ?? m).toLowerCase()}`} text="The computer plays on from this moment."
                onClick={() => { close(); game.takeOver(m); }}
              />
            ))}
            <Option title="Move troops" text="Change where and when each one went." onClick={() => { close(); game.setEditing(true); }} />
            <label className="check">
              <input type="checkbox" checked={kept} onChange={(e) => game.compare(e.target.checked)} /> Keep this attack beside the next one
            </label>
          </>
        )}
      </Popover>
      {clip.on
        ? <button type="button" className="danger" onClick={() => void clip.toggle()}>Stop and save clip</button>
        : (
          <Popover up label="Share">
            {(close) => (
              <>
                <Option title="Record clip" text="Film the screen until you stop it." onClick={() => { close(); void clip.toggle(); }} />
                {replay && (
                  <a className="option" href={replay} download="battle.json" onClick={close}>
                    <strong>Save replay</strong><span>A file that opens here again.</span>
                  </a>
                )}
              </>
            )}
          </Popover>
        )}
      <button type="button" onClick={() => game.takeOver("person", firstSub(battle))}>{battle.mind === "person" ? "Attack again" : "Attack it yourself"}</button>
      {beside && <button type="button" onClick={() => game.compare(false)}>Stop comparing</button>}
      {clip.error && <p role="alert">{clip.error}</p>}
    </div>
  );
}
