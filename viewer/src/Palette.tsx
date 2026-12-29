import { useState } from "react";
import type { Placeable } from "./api";
import { ThingCard } from "./ThingCard";
import { Tabs } from "./Tabs";
import type { CardDrag } from "./useCardDrag";
import { type Village, countOf } from "./village";

interface PaletteProps {
  village: Village;
  placeable: readonly Placeable[];
  brush: Placeable | null;
  onBrush: (thing: Placeable | null) => void;
  /** what dragging a card onto the map does */
  dragOf: (thing: Placeable) => CardDrag;
}

const GROUPS: Record<string, Placeable["class"][]> = {
  Defenses: ["Defense", "Wall"], Traps: ["Trap"], Heroes: ["Hero"], Resources: ["Resource"], Army: ["Army", "Other"],
};

/** Everything a Town Hall can have, with how many are still to be placed. */
export function Palette({ village, placeable, brush, onBrush, dragOf }: PaletteProps) {
  const [tab, setTab] = useState("Defenses");
  const left = (t: Placeable) => Math.max(t.count - countOf(village, t.name), 0);
  const inGroup = (title: string) => placeable.filter((t) => t.count > 0 && GROUPS[title]!.includes(t.class));
  const tabs = Object.keys(GROUPS).filter((title) => inGroup(title).length > 0).map((title) => {
    const some = inGroup(title).reduce((sum, t) => sum + left(t), 0);
    return { key: title, title, ...(some ? { note: `${some} left` } : {}) };
  });
  const open = tabs.some((t) => t.key === tab) ? tab : "Defenses";
  return (
    <div className="palette">
      <Tabs tabs={tabs} chosen={open} onChoose={setTab} />
      <div className="tray">
        {inGroup(open).map((t) => (
          <ThingCard
            key={t.name} thing={t} left={left(t)} pressed={brush?.name === t.name} drag={dragOf(t)}
            onClick={() => onBrush(brush?.name === t.name ? null : t)}
          />
        ))}
      </div>
    </div>
  );
}
