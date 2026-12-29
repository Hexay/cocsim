import { Icon } from "./Icon";
import type { Battle } from "./useGame";
import { clockText } from "./playback";

interface TimelineProps {
  battle: Battle;
  /** the last moment that can be shown */
  last: number;
  sub: number;
  playing: boolean;
  speed: number;
  /** being fought right now: there is nothing to go back to yet */
  live: boolean;
  onPlay: (playing: boolean) => void;
  onSpeed: (speed: number) => void;
  onSeek: (sub: number) => void;
}

const SPEEDS = [0.5, 1, 2, 4, 8];

export function Timeline({ battle, last: reached, sub, playing, speed, live, onPlay, onSpeed, onSeek }: TimelineProps) {
  const first = battle.frames[0]?.sub ?? 0;
  const last = Math.max(reached, first + 1);
  const left = (at: number) => `${((at - first) / (last - first)) * 100}%`;
  const stars = battle.frames.filter((f, i) => f.stars > (battle.frames[i - 1]?.stars ?? 0));
  const ended = battle.over !== null && sub >= last;
  const [does, sign] = ended ? (["Replay", "replay"] as const) : playing ? (["Pause", "pause"] as const) : (["Play", "play"] as const);
  return (
    <div className="timeline">
      <button
        type="button"
        className="round play"
        aria-label={does}
        title={does}
        onClick={() => {
          if (ended) onSeek(first);
          onPlay(ended || !playing);
        }}
      >
        <Icon name={sign} />
      </button>
      {!live && <div className="track">
        <div className="marks" aria-hidden="true">
          {battle.taps.filter((t) => t.sub <= last).map((t, i) => <i key={i} className={t.refused ? "tap refused" : "tap"} style={{ left: left(t.sub) }} />)}
          {stars.map((f) => <b key={f.sub} style={{ left: left(f.sub) }}><Icon name="star" size={12} /></b>)}
        </div>
        <input
          type="range"
          aria-label="Moment of the battle"
          min={first}
          max={last}
          value={Math.min(sub, last)}
          onChange={(e) => {
            onPlay(false);
            onSeek(Number(e.target.value));
          }}
        />
      </div>}
      {!live && <output className="clock">{clockText(sub - first)} / {clockText(last - first)}</output>}
      <select aria-label="Speed" value={speed} onChange={(e) => onSpeed(Number(e.target.value))}>
        {SPEEDS.map((s) => <option key={s} value={s}>{s}×</option>)}
      </select>
    </div>
  );
}
