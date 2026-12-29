import { Icon } from "./Icon";

interface PlayControlsProps {
  playing: boolean;
  /** the end is on screen */
  ended: boolean;
  speed: number;
  onToggle: () => void;
  onSpeed: (speed: number) => void;
}

const SPEEDS = [0.5, 1, 2, 4, 8];

export function PlayControls({ playing, ended, speed, onToggle, onSpeed }: PlayControlsProps) {
  const [does, sign] = ended ? (["Replay", "replay"] as const) : playing ? (["Pause", "pause"] as const) : (["Play", "play"] as const);
  return (
    <>
      <button type="button" className="round play" aria-label={does} title={`${does} (Space)`} onClick={onToggle}>
        <Icon name={sign} />
      </button>
      <select aria-label="Speed" value={speed} onChange={(e) => onSpeed(Number(e.target.value))}>
        {SPEEDS.map((s) => <option key={s} value={s}>{s}×</option>)}
      </select>
    </>
  );
}
