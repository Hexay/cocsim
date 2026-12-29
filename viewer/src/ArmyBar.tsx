import type { Frame, Kind, Layout } from "./api";
import { useIcons } from "./artwork";
import { Card } from "./Card";
import type { CardDrag } from "./useCardDrag";

interface ArmyBarProps {
  layout: Layout;
  frame: Frame;
  /** the card in hand, or null when the battle is only watched */
  chosen: number | null;
  /** abilities can be used at any moment, as when an attack is planned */
  anyAbility: boolean;
  onChoose: (kind: number) => void;
  onAbility: (kind: number) => void;
  /** what dragging a card onto the map does */
  dragOf: (kind: number) => CardDrag;
}

const iconOf = (kind: Kind) => `${kind.method === "ability" ? "ability" : kind.table}/${kind.name}`;

export function ArmyBar({ layout, frame, chosen, anyAbility, onChoose, onAbility, dragOf }: ArmyBarProps) {
  const icons = useIcons();
  const watching = chosen === null;
  return (
    <div className={watching ? "army still" : "army"}>
      {layout.kinds.map((kind, i) => {
        const ability = kind.method === "ability";
        if (kind.method === "wait" || (ability && watching)) return null;
        const count = frame.left[i] ?? 0;
        return (
          <Card
            key={i} label={kind.label} title={kind.castle ? `${kind.label}, from the Clan Castle` : kind.label} picture={icons[iconOf(kind)]}
            count={ability ? undefined : count} pressed={!ability && chosen === i}
            disabled={ability ? !anyAbility && !frame.ready[i] : count === 0 || (!watching && kind.method === "carried")}
            drag={watching || ability ? undefined : dragOf(i)}
            onClick={watching ? undefined : () => (ability ? onAbility : onChoose)(i)}
          />
        );
      })}
    </div>
  );
}
