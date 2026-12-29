const LINES = {
  close: "M6 6l12 12M18 6L6 18",
  undo: "M8 5L4 9l4 4M4 9h10a6 6 0 0 1 0 12h-3",
  redo: "M16 5l4 4-4 4M20 9H10a6 6 0 0 0 0 12h3",
  replay: "M4 4v6h6M4.6 10A8 8 0 1 1 4 14",
  turnRight: "M20 4v6h-6M19.4 10A8 8 0 1 0 20 14",
  minus: "M6 12h12",
  plus: "M6 12h12M12 6v12",
  eye: "M2 12c4-8 16-8 20 0-4 8-16 8-20 0zM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0z",
} as const;
const SHAPES = {
  play: "M8 5.2v13.6a.8.8 0 0 0 1.2.7l11-6.8a.8.8 0 0 0 0-1.4l-11-6.8a.8.8 0 0 0-1.2.7z",
  pause: "M7 5h3.5v14H7zM13.5 5H17v14h-3.5z",
  star: "M12 2.5l2.9 6.2 6.8.8-5 4.6 1.3 6.7-6-3.4-6 3.4 1.3-6.7-5-4.6 6.8-.8z",
} as const;

interface IconProps {
  name: keyof typeof LINES | keyof typeof SHAPES;
  size?: number;
}

/** A picture on a button; what the button does is said by the button. */
export function Icon({ name, size = 18 }: IconProps) {
  const line = name in LINES;
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true" fill={line ? "none" : "currentColor"} stroke={line ? "currentColor" : "none"} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d={line ? LINES[name as keyof typeof LINES] : SHAPES[name as keyof typeof SHAPES]} />
    </svg>
  );
}
