import type { ReactNode } from "react";

interface TopBarProps {
  building: boolean;
  hasBattle: boolean;
  onAttack: () => void;
  onGo: (page: "battle" | "village") => void;
  children: ReactNode;
}

/** The two things there are to do, in the same corner of every screen. */
export function TopBar({ building, hasBattle, onAttack, onGo, children }: TopBarProps) {
  return (
    <nav className="top">
      {building && hasBattle && <button type="button" onClick={() => onGo("battle")}>Back to battle</button>}
      {!building && <button type="button" className="green" onClick={() => onGo("village")}>Build</button>}
      <button type="button" className="orange" onClick={onAttack}>{building ? "Attack this village" : "Attack"}</button>
      {children}
    </nav>
  );
}
