import { useEffect, useState } from "react";
import { type Menu, getMenu } from "./api";
import { type Art, loadArt } from "./art";
import { ArtworkContext } from "./artwork";
import { Loading } from "./Loading";
import { Pictures } from "./pictures";
import { Screens } from "./Screens";

interface Drawn {
  art: Art;
  pictures: Pictures;
  icons: Record<string, string>;
}

export function App() {
  const [menu, setMenu] = useState<Menu | null>(null);
  const [error, setError] = useState("");
  const [drawn, setDrawn] = useState<Drawn | null>(null);
  /** whether it is known if there is art */
  const [settled, setSettled] = useState(false);

  useEffect(() => {
    getMenu().then(setMenu).catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
    loadArt().then(async (art) => {
      if (!art) return;
      const pictures = new Pictures(art);
      setDrawn({ art, pictures, icons: {} });
      setSettled(true);
      setDrawn({ art, pictures, icons: await pictures.icons() });
    }).catch((e: unknown) => console.error("The art can't be used:", e)).finally(() => setSettled(true));
  }, []);

  return (
    <ArtworkContext.Provider value={{ icons: drawn?.icons ?? {}, pictures: drawn?.pictures }}>
      {error && <p className="cover">Can't reach the viewer's server: {error}</p>}
      {!error && !(menu && settled) && <Loading text="Loading" />}
      {menu && settled && <Screens menu={menu} art={drawn?.art} onMenu={setMenu} />}
    </ArtworkContext.Provider>
  );
}
