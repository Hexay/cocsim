import { Icon } from "./Icon";
import type { Battle } from "./useGame";
import { clockText } from "./playback";

interface TimelineProps {
  battle: Battle;
  /** the last moment that can be shown */
  last: number;
  sub: number;
  onSeek: (sub: number) => void;
}

/** The battle from start to end, to move through, and the time. */
export function Timeline({ battle, last: reached, sub, onSeek }: TimelineProps) {
  const first = battle.frames[0]?.sub ?? 0;
  const last = Math.max(reached, first + 1);
  const left = (at: number) => `${((at - first) / (last - first)) * 100}%`;
  const stars = battle.frames.filter((f, i) => f.stars > (battle.frames[i - 1]?.stars ?? 0));
  return (
    <>
      <div className="track">
        <div className="marks" aria-hidden="true">
          {battle.taps.filter((t) => t.sub <= last).map((t, i) => <i key={i} className={t.refused ? "tap refused" : "tap"} style={{ left: left(t.sub) }} />)}
          {stars.map((f) => <b key={f.sub} style={{ left: left(f.sub) }}><Icon name="star" size={12} /></b>)}
        </div>
        <input
          type="range" aria-label="Moment of the battle" min={first} max={last} value={Math.min(sub, last)}
          onChange={(e) => onSeek(Number(e.target.value))}
        />
      </div>
      <output className="clock">{clockText(sub - first)} / {clockText(last - first)}</output>
    </>
  );
}
