import { type RefObject, useRef, useState } from "react";
import { film, save } from "./clip";

/** Films what is on `stage`. `captions` and `sounds` are asked for as they are needed. */
export function useClip(stage: RefObject<HTMLElement | null>, captions: () => string[], sounds: () => MediaStreamTrack[]) {
  const filming = useRef<ReturnType<typeof film> | null>(null);
  const latest = useRef(captions);
  latest.current = captions;
  const [on, setOn] = useState(false);
  const [error, setError] = useState("");
  const toggle = async () => {
    try {
      if (filming.current) {
        const { file, name } = await filming.current.stop();
        filming.current = null;
        save(file, name);
      } else if (stage.current) {
        filming.current = film(stage.current, () => latest.current(), sounds());
      }
      setOn(filming.current !== null);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return { on, error, toggle };
}

export type Clip = ReturnType<typeof useClip>;
