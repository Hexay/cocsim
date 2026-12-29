import { useContext, useEffect, useRef, useState } from "react";
import { type VillageRef, getThings, getVillage } from "./api";
import { ArtworkContext } from "./artwork";
import { Field } from "./Field";
import { keyOfRef } from "./bases";
import { asBattle, fromBase, keyOf } from "./village";

interface VillagePreviewProps {
  village: VillageRef;
  townHall: number;
}

/** A village as it stands, to look at only. */
export function VillagePreview({ village, townHall }: VillagePreviewProps) {
  const { pictures } = useContext(ArtworkContext);
  const still = useRef(0);
  const [battle, setBattle] = useState<ReturnType<typeof asBattle> | null>(null);
  const [error, setError] = useState("");
  const key = `${townHall} ${keyOfRef(village)}`;
  useEffect(() => {
    let wanted = true;
    setError("");
    Promise.all([village.type === "base" ? village : getVillage(village), getThings(townHall)]).then(([{ base }, { things }]) => {
      if (wanted) setBattle(asBattle(fromBase(base), new Map(things.map((t) => [keyOf(t), t]))));
    }).catch((e: unknown) => { if (wanted) setError(e instanceof Error ? e.message : String(e)); });
    return () => { wanted = false; };
    // the key stands for the village, which is a new object each time
  }, [key]);
  return (
    <div className="preview" aria-label="How the village looks" role="img">
      {battle && <Field battle={battle} sub={still} view="isometric" art={pictures?.art} thought={undefined} hiddenThings ranges={false} onTap={() => undefined} />}
      {error && <p role="alert">{error}</p>}
    </div>
  );
}
