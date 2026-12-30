import { type ReactNode, useEffect, useRef } from "react";
import { Icon } from "./Icon";

interface WindowProps {
  title: string;
  onClose: () => void;
  /** stays in sight below what scrolls */
  foot?: ReactNode;
  children: ReactNode;
}

/** A window over everything else. The cross, Escape and a click beside it close it. */
export function Window({ title, onClose, foot, children }: WindowProps) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    if (dialog.current?.open) return;
    dialog.current?.showModal();
    // or the cross would be the first thing chosen
    dialog.current?.focus();
  }, []);
  return (
    <dialog
      ref={dialog} className="window" tabIndex={-1} aria-label={title}
      // file inputs and windows inside this one send these events too
      onCancel={(e) => { if (e.target === dialog.current) { e.preventDefault(); onClose(); } }}
      onClick={(e) => { if (e.target === dialog.current) onClose(); }}
    >
      <div className="frame">
        <header>
          <h2>{title}</h2>
          <button type="button" className="round" aria-label="Close" onClick={onClose}><Icon name="close" /></button>
        </header>
        <div className="body">{children}</div>
        {foot && <footer>{foot}</footer>}
      </div>
    </dialog>
  );
}
