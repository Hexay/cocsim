import type { Frame } from "./api";
import { clockText } from "./playback";

interface ScoreProps {
  frame: Frame;
  title?: string;
}

export function Score({ frame, title }: ScoreProps) {
  return (
    <div className="score">
      {title && <em>{title}</em>}
      <strong aria-label={`${frame.stars} stars`}>{"★".repeat(frame.stars)}<s>{"★".repeat(3 - frame.stars)}</s></strong>
      <span>{frame.percent}%</span>
      <span>{frame.timeLeft === null ? "Not started" : `${clockText(frame.timeLeft)} left`}</span>
    </div>
  );
}
