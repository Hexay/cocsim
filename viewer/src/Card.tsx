import { createPortal } from "react-dom";
import { type CardDrag, useCardDrag } from "./useCardDrag";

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
  /** glows: it can be used now */
  ready?: boolean;
  /** from 0 to 1 */
  health?: number;
  onClick?: () => void;
  drag?: CardDrag;
  /** by right-click or Delete */
  onRemove?: () => void;
}

/** A troop, spell, building or anything else that comes as a picture. */
export function Card({ label, picture, title = label, count, named, pressed, disabled, ready, health, onClick, drag, onRemove }: CardProps) {
  const { carried, handlers } = useCardDrag(drag);
  return (
    <button
      type="button" className={`card ${drag ? "loose" : ""} ${ready ? "ready" : ""}`} title={title} aria-label={count === undefined ? label : `${label}, ${count}`} aria-pressed={pressed} disabled={disabled}
      onClick={onClick} {...handlers}
      onContextMenu={(e) => { e.preventDefault(); onRemove?.(); }}
      onKeyDown={(e) => { if (e.key === "Delete" || e.key === "Backspace") onRemove?.(); }}
    >
      {picture ? <img src={picture} alt="" draggable={false} /> : <span className="blank">{!named && label}</span>}
      {count !== undefined && <b>{count}</b>}
      {health !== undefined && <i className="health"><i style={{ width: `${health * 100}%` }} /></i>}
      {named && <small>{label}</small>}
      {carried && createPortal(
        <div className={carried.fits ? "carried" : "carried off"} style={{ left: carried.x, top: carried.y }} aria-hidden="true">
          {picture ? <img src={picture} alt="" /> : label}
        </div>, document.body)}
    </button>
  );
}
