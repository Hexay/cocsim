import { useEffect, useRef } from "react";
import { Icon } from "./Icon";
import type { Tap } from "./api";
import { SUB_MS, clockText } from "./playback";
import { type Battle, firstSub, why } from "./useGame";

interface EditPanelProps {
  battle: Battle;
  chosen: number | null;
  canUndo: boolean;
  canRedo: boolean;
  notice: string;
  onChoose: (tap: number | null) => void;
  onChange: (taps: Tap[]) => void;
  onSeek: (sub: number) => void;
  onUndo: () => void;
  onRedo: () => void;
  onDone: () => void;
}

/** Shown before a tap one jumps to. */
const LEAD = 60;

/** The attack as a list of taps, each of which can be moved in time or taken out. */
export function EditPanel({ battle, chosen, canUndo, canRedo, notice, onChoose, onChange, onSeek, onUndo, onRedo, onDone }: EditPanelProps) {
  const first = firstSub(battle);
  const row = useRef<HTMLLIElement>(null);
  useEffect(() => row.current?.scrollIntoView({ block: "nearest" }), [chosen]);
  const retime = (i: number, seconds: number) => {
    if (Number.isFinite(seconds)) {
      const sub = first + Math.max(Math.round((seconds * 1000) / SUB_MS), 0);
      onChange(battle.taps.map((t, k) => (k === i ? { ...t, sub } : t)));
    }
  };
  return (
    <aside className="side">
      <h3>Move troops</h3>
      <p>Drag a dot to move a troop. To add one, go to its moment, pick its card and click the map.</p>
      <div className="row">
        <button type="button" className="round" aria-label="Undo" disabled={!canUndo} onClick={onUndo}><Icon name="undo" /></button>
        <button type="button" className="round" aria-label="Redo" disabled={!canRedo} onClick={onRedo}><Icon name="redo" /></button>
        <button type="button" className="main" onClick={onDone}>Done</button>
      </div>
      {notice && <p role="alert">{notice}</p>}
      <ol className="taps">
        {battle.taps.map((tap, i) => {
          const label = battle.layout.kinds[tap.kind]?.label ?? "";
          return (
            <li key={i} ref={i === chosen ? row : undefined}>
              <button
                type="button" aria-pressed={i === chosen} title={tap.refused ? why(tap.refused) : undefined}
                className={tap.refused ? "line refused" : "line"}
                onClick={() => { onChoose(i === chosen ? null : i); onSeek(Math.max(tap.sub - LEAD, first)); }}
              >
                <span>{clockText(tap.sub - first)}</span> {label}
              </button>
              {i === chosen && (
                <div className="row">
                  <label>
                    Seconds
                    <input
                      key={tap.sub} type="number" step={0.1} min={0} defaultValue={(((tap.sub - first) * SUB_MS) / 1000).toFixed(1)}
                      onBlur={(e) => { if (e.target.value !== e.target.defaultValue) retime(i, e.target.valueAsNumber); }}
                      onKeyDown={(e) => { if (e.key === "Enter") e.currentTarget.blur(); }}
                    />
                  </label>
                  <button type="button" className="danger" onClick={() => { onChoose(null); onChange(battle.taps.filter((_, k) => k !== i)); }}>Remove</button>
                  {tap.refused && <p role="alert">{why(tap.refused)}</p>}
                </div>
              )}
            </li>
          );
        })}
      </ol>
    </aside>
  );
}
