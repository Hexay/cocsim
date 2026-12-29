import type { Frame } from "./api";
import { clockText } from "./playback";

interface ScoreProps {
  frame: Frame;
  title?: string;
}

const STARS = [1, 2, 3];

export function Score({ frame, title }: ScoreProps) {
  return (
    <div className="score">
      {title && <em>{title}</em>}
      <strong aria-label={`${frame.stars} stars`}>{STARS.map((n) => <i key={n} className={n <= frame.stars ? "won" : ""}>★</i>)}</strong>
      <span className="percent">{frame.percent}%</span>
      <span>{frame.timeLeft === null ? "Not started" : `${clockText(frame.timeLeft)} left`}</span>
    </div>
  );
}
