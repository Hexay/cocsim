import type { ReactNode } from "react";
import { Icon } from "./Icon";
import { Popover } from "./Popover";
import type { View } from "./projection";

export interface Shown {
  view: View;
  hiddenThings: boolean;
  ranges: boolean;
  sound: boolean;
  /** what the attacker chooses, and its odds */
  thinking: boolean;
}

interface ViewMenuProps {
  shown: Shown;
  /** how it is at first; a dot tells when anything differs */
  first: Shown;
  building: boolean;
  hasSound: boolean;
  /** the download of the game's art */
  offer: ReactNode;
  onChange: (shown: Shown) => void;
}

/** What is shown and heard; nothing here changes a battle. */
export function ViewMenu({ shown, first, building, hasSound, offer, onChange }: ViewMenuProps) {
  const changed = (Object.keys(first) as (keyof Shown)[]).some((k) => shown[k] !== first[k]);
  const box = (label: string, checked: boolean, more: (on: boolean) => Partial<Shown>) => (
    <label className="check">
      <input type="checkbox" checked={checked} onChange={(e) => onChange({ ...shown, ...more(e.target.checked) })} /> {label}
    </label>
  );
  return (
    <Popover title="View" className={changed ? "round changed" : "round"} label={<Icon name="eye" size={20} />}>
      {() => (
        <>
          <h3>View</h3>
          {box("From above", shown.view === "top", (on) => ({ view: on ? "top" : "isometric" }))}
          {box("Anti-air ranges", shown.ranges, (ranges) => ({ ranges }))}
          {!building && box("Hidden traps and Teslas", shown.hiddenThings, (hiddenThings) => ({ hiddenThings }))}
          {!building && box("What the attacker is thinking", shown.thinking, (thinking) => ({ thinking }))}
          {!building && hasSound && box("Sound", shown.sound, (sound) => ({ sound }))}
          {changed && <button type="button" onClick={() => onChange(first)}>Back to normal</button>}
          {offer}
        </>
      )}
    </Popover>
  );
}
