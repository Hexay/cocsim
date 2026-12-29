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

const iconOf = (kind: Kind) => `${kind.table}/${kind.name}`;

export function ArmyBar({ layout, frame, chosen, anyAbility, onChoose, onAbility, dragOf }: ArmyBarProps) {
  const icons = useIcons();
  const watching = chosen === null;
  return (
    <div className={watching ? "army still" : "army"}>
      {layout.kinds.map((kind, i) => {
        if (kind.method === "wait" || kind.method === "ability") return null;
        const count = frame.left[i] ?? 0;
        const title = kind.castle ? `${kind.label}, from the Clan Castle` : kind.label;
        const ability = layout.kinds.findIndex((k) => k.method === "ability" && k.id === kind.id);
        // a hero's card becomes its ability where it is
        if (kind.method === "hero" && count === 0 && !watching && ability >= 0) {
          const [{ label, name }, ready] = [layout.kinds[ability]!, anyAbility || Boolean(frame.ready[ability])];
          return (
            <Card
              key={i} label={label} picture={icons[`ability/${name}`] ?? icons[iconOf(kind)]} ready={ready} disabled={!ready}
              onClick={() => onAbility(ability)}
            />
          );
        }
        return (
          <Card
            key={i} label={kind.label} title={title} picture={icons[iconOf(kind)]} count={count} pressed={chosen === i}
            disabled={count === 0 || (!watching && kind.method === "carried")}
            drag={watching ? undefined : dragOf(i)} onClick={watching ? undefined : () => onChoose(i)}
          />
        );
      })}
    </div>
  );
}
