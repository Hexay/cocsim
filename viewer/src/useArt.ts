import { useEffect, useState } from "react";
import { type ArtStatus, changeArt, getArtStatus } from "./api";
import { type Art, loadArt } from "./art";
import { Pictures } from "./pictures";

interface Drawn {
  art: Art;
  pictures: Pictures;
  icons: Record<string, string>;
}

const EVERY_MS = 1000;

/** The game's art, if it is on this computer, and its download. */
export function useArt() {
  const [status, setStatus] = useState<ArtStatus | null>(null);
  const [drawn, setDrawn] = useState<Drawn | null>(null);
  /** whether it is known if there is art */
  const [settled, setSettled] = useState(false);

  useEffect(() => {
    getArtStatus().then(setStatus).catch(() => setSettled(true));
  }, []);

  useEffect(() => {
    if (status?.type !== "running") return;
    const timer = setTimeout(() => {
      // a new object asks again after a lost reply
      getArtStatus().then(setStatus).catch(() => setStatus({ ...status }));
    }, EVERY_MS);
    return () => clearTimeout(timer);
  }, [status]);

  const type = status?.type;
  useEffect(() => {
    if (!type) return;
    if (type !== "ready") return setSettled(true);
    loadArt().then(async (art) => {
      if (!art) return;
      const pictures = new Pictures(art);
      setDrawn({ art, pictures, icons: {} });
      setSettled(true);
      setDrawn({ art, pictures, icons: await pictures.icons() });
    }).catch((e: unknown) => console.error("The art can't be used:", e)).finally(() => setSettled(true));
  }, [type]);

  const change = (what: "start" | "stop") => {
    changeArt(what).then(setStatus).catch((e: unknown) => setStatus({ type: "failed", error: e instanceof Error ? e.message : String(e) }));
  };
  return { status, drawn, settled, change };
}
