import type { Frame, Kind, Layout } from "./api";
import { useIcon } from "./artwork";
import { Card } from "./Card";
import type { CardDrag } from "./useCardDrag";

interface ArmyBarProps {
  layout: Layout;
  frame: Frame;
  /** the kinds of what was placed and is not in the frame yet */
  coming: readonly number[];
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
const ATTACKERS = 0;

/** The share of its hitpoints an attacking hero has left, 0 once it fell. */
export function healthOf(frame: Pick<Frame, "units" | "away">, hero: number): number {
  const [, , , , left, full] = [...frame.units, ...frame.away].find((u) => u[1] === hero && u[6] === ATTACKERS) ?? [];
  return left && full ? Math.min(Math.max(left / full, 0), 1) : 0;
}

export function ArmyBar({ layout, frame, coming, chosen, anyAbility, onChoose, onAbility, dragOf }: ArmyBarProps) {
  const icon = useIcon();
  const watching = chosen === null;
  return (
    <div className={watching ? "army still" : "army"} onWheel={(e) => { e.currentTarget.scrollLeft += e.deltaY; }}>
      {layout.kinds.map((kind, i) => {
        if (kind.method === "wait" || kind.method === "ability") return null;
        const count = frame.left[i] ?? 0;
        if (kind.method === "redeploy" && count === 0) return null;
        const title = kind.castle ? `${kind.label}, from the Clan Castle` : kind.label;
        // a hero's card stays where it is, for its health and its ability
        if (kind.method === "hero" && count === 0) {
          const health = coming.includes(i) ? 1 : healthOf(frame, kind.id);
          const ability = watching ? -1 : layout.kinds.findIndex((k) => k.method === "ability" && k.id === kind.id);
          const ready = ability >= 0 && (anyAbility || Boolean(frame.ready[ability]));
          return (
            <Card
              key={i} label={layout.kinds[ability]?.label ?? kind.label} title={`${kind.label}, ${Math.ceil(health * 100)}% health`} health={health}
              picture={(ability >= 0 ? icon(`ability/${kind.name}`) : undefined) ?? icon(iconOf(kind))}
              ready={ready} disabled={watching ? health === 0 : !ready} onClick={watching ? undefined : () => onAbility(ability)}
            />
          );
        }
        return (
          <Card
            key={i} label={kind.label} title={title} picture={icon((kind.method === "redeploy" && frame.recalled) || iconOf(kind))} ready={kind.method === "redeploy"} count={count} pressed={chosen === i}
            disabled={count === 0 || (!watching && kind.method === "carried")}
            drag={watching ? undefined : dragOf(i)} onClick={watching ? undefined : () => onChoose(i)}
          />
        );
      })}
    </div>
  );
}
