import { useEffect, useState } from "react";
import { type Menu, getMenu } from "./api";
import { ArtOffer } from "./ArtOffer";
import { ArtworkContext } from "./artwork";
import { Loading } from "./Loading";
import { Screens } from "./Screens";
import { useArt } from "./useArt";

export function App() {
  const [menu, setMenu] = useState<Menu | null>(null);
  const [error, setError] = useState("");
  const { status, drawn, settled, change } = useArt();

  useEffect(() => {
    getMenu().then(setMenu).catch((e: unknown) => setError(e instanceof Error ? e.message : String(e)));
  }, []);

  return (
    <ArtworkContext.Provider value={{ icon: (name) => drawn?.pictures.icon(name), pictures: drawn?.pictures, art: drawn?.art }}>
      {error && <p className="cover">Can't reach the viewer's server: {error}</p>}
      {!error && !(menu && settled) && <Loading text="Loading" />}
      {menu && settled && (
        <Screens menu={menu} art={drawn?.art} offer={status && <ArtOffer status={status} onChange={change} />} onMenu={setMenu} />
      )}
    </ArtworkContext.Provider>
  );
}
