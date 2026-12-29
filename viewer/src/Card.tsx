interface CardProps {
  label: string;
  /** an image address; without one the label is written out */
  picture: string | undefined;
  /** more about it, shown on hover */
  title?: string;
  count?: number;
  /** the label is written under the picture */
  named?: boolean;
  pressed?: boolean;
  disabled?: boolean;
  onClick?: () => void;
  /** by right-click or Delete */
  onRemove?: () => void;
}

/** A troop, spell, building or anything else that comes as a picture. */
export function Card({ label, picture, title = label, count, named, pressed, disabled, onClick, onRemove }: CardProps) {
  return (
    <button
      type="button" className="card" title={title} aria-label={count === undefined ? label : `${label}, ${count}`} aria-pressed={pressed} disabled={disabled}
      onClick={onClick}
      onContextMenu={(e) => { e.preventDefault(); onRemove?.(); }}
      onKeyDown={(e) => { if (e.key === "Delete" || e.key === "Backspace") onRemove?.(); }}
    >
      {picture ? <img src={picture} alt="" /> : <span className="blank">{!named && label}</span>}
      {count !== undefined && <b>{count}</b>}
      {named && <small>{label}</small>}
    </button>
  );
}
