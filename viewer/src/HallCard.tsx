import { usePicture } from "./artwork";
import { Card } from "./Card";

interface HallCardProps {
  townHall: number;
  pressed: boolean;
  onClick: () => void;
}

export function HallCard({ townHall, pressed, onClick }: HallCardProps) {
  const picture = usePicture(`buildings/Town Hall-${townHall}`);
  return <Card label={`Town Hall ${townHall}`} picture={picture} count={townHall} pressed={pressed} onClick={onClick} />;
}
