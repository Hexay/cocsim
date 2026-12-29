import { type ReactNode, useEffect, useRef, useState } from "react";

interface PopoverProps {
  label: ReactNode;
  /** said instead of the label when that is only a picture */
  title?: string;
  className?: string;
  /** opens upwards */
  up?: boolean;
  children: (close: () => void) => ReactNode;
}

/** A button with a small panel that a click elsewhere or Escape closes. */
export function Popover({ label, title, className = "", up = false, children }: PopoverProps) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => { if (!root.current?.contains(e.target as Node)) setOpen(false); };
    const leave = (e: KeyboardEvent) => { if (e.key === "Escape") setOpen(false); };
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("keydown", leave);
    return () => {
      window.removeEventListener("pointerdown", away, true);
      window.removeEventListener("keydown", leave);
    };
  }, [open]);
  return (
    <div className="popover" ref={root}>
      <button type="button" className={className} aria-label={title} title={title} aria-expanded={open} onClick={() => setOpen(!open)}>{label}</button>
      {open && <div className={up ? "sheet up" : "sheet"}>{children(() => setOpen(false))}</div>}
    </div>
  );
}
