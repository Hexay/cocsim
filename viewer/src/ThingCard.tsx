import type { Placeable } from "./api";
import { useIcons, usePicture } from "./artwork";
import { Card } from "./Card";
import type { CardDrag } from "./useCardDrag";
import { spaced } from "./village";

interface ThingCardProps {
  thing: Placeable;
  left: number;
  pressed: boolean;
  onClick: () => void;
  drag: CardDrag;
}

/** A building, trap or hero to place. */
export function ThingCard({ thing, left, pressed, onClick, drag }: ThingCardProps) {
  const icon = useIcons()[`heroes/${thing.name}`];
  const picture = usePicture(`${thing.table}/${thing.name}-${thing.top}`);
  return (
    <Card
      label={spaced(thing.name)} picture={thing.table === "heroes" ? icon : picture} count={left} named pressed={pressed}
      disabled={left === 0} onClick={onClick} drag={drag}
    />
  );
}
