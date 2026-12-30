import { createContext, useContext, useEffect, useState } from "react";
import type { Art } from "./art";
import type { Pictures } from "./pictures";

interface Artwork {
  /** the image address of "table/name", if it has art and that is here */
  icon: (name: string) => string | undefined;
  pictures: Pictures | undefined;
  /** what villages and battles are drawn with */
  art: Art | undefined;
}

export const ArtworkContext = createContext<Artwork>({ icon: () => undefined, pictures: undefined, art: undefined });

export const useIcon = () => useContext(ArtworkContext).icon;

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
