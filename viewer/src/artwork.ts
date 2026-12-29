import { createContext, useContext, useEffect, useState } from "react";
import type { Pictures } from "./pictures";

interface Artwork {
  /** "table/name" -> image address, for those with art */
  icons: Record<string, string>;
  pictures: Pictures | undefined;
}

export const ArtworkContext = createContext<Artwork>({ icons: {}, pictures: undefined });

export const useIcons = () => useContext(ArtworkContext).icons;

/** The image address of a building's or trap's art part, once it is drawn. */
export function usePicture(part: string): string | undefined {
  const { pictures } = useContext(ArtworkContext);
  const [drawn, setDrawn] = useState<{ part: string; address: string }>();
  useEffect(() => {
    let wanted = true;
    pictures?.of(part).then((address) => { if (wanted && address) setDrawn({ part, address }); }).catch(() => undefined);
    return () => { wanted = false; };
  }, [pictures, part]);
  return drawn?.part === part ? drawn.address : undefined;
}
