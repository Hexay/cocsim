import { useEffect, useRef, useState } from "react";
import { type Started, start } from "../api";
import { NO_ARMY } from "../army";
import { Field } from "../Field";

interface HallPreviewProps {
  townHall: number;
}

/** A Town Hall's village before the battle. */
export function HallPreview({ townHall }: HallPreviewProps) {
  const still = useRef(0);
  const [battle, setBattle] = useState<Started | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let wanted = true;
    setError("");
    start({ village: { type: "starter", townHall }, attacker: townHall, choice: NO_ARMY, mind: "person", seed: 1 })
      .then((next) => { if (wanted) setBattle(next); })
      .catch((e: unknown) => { if (wanted) setError(e instanceof Error ? e.message : String(e)); });
    return () => { wanted = false; };
  }, [townHall]);
  return (
    <div className="preview" aria-label="How the village looks" role="img">
      {battle && (
        <Field battle={battle} sub={still} view="isometric" art={undefined} thought={undefined} hiddenThings={false} ranges={false} raised={0} onTap={() => undefined} />
      )}
      {error && <p role="alert">{error}</p>}
    </div>
  );
}
