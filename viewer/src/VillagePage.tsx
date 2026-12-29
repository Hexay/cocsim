import { useEffect, useState } from "react";
import { type Menu, type Named, type Placeable, remove, saveVillage } from "./api";
import type { Shows } from "./Arena";
import { Palette } from "./Palette";
import { PiecePanel } from "./PiecePanel";
import type { VillageState } from "./useVillage";
import { atLevel, keyOf, toBase } from "./village";
import { VillageFiles } from "./VillageFiles";
import { VillageMap } from "./VillageMap";
import { VillagePicker, type Picked } from "./VillagePicker";

interface VillagePageProps {
  menu: Menu;
  state: VillageState;
  shows: Shows;
  icons: Record<string, string>;
  onMenu: (menu: Menu) => void;
  onAttack: (village: Named) => void;
}

export function VillagePage({ menu, state, shows, icons, onMenu, onAttack }: VillagePageProps) {
  const { village, things, placeable, name, setName, chosen, setChosen, error, setError, open, change, remove: take, undo, redo } = state;
  const [picked, setPicked] = useState<Picked>({ townHall: village?.townHall ?? 9, ref: { type: "starter", townHall: village?.townHall ?? 9 } });
  const [brush, setBrush] = useState<Placeable | null>(null);
  const [notice, setNotice] = useState("");
  const piece = village?.pieces.find((p) => p.id === chosen);
  const thing = piece && things.get(keyOf(piece));

  useEffect(() => {
    if (!village) void open(picked.ref);
  }, [village, open, picked]);

  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
      const command = e.ctrlKey || e.metaKey;
      if (e.key === "Escape") setBrush(null);
      else if ((e.key === "Delete" || e.key === "Backspace") && piece && piece.name !== "Town Hall") take(piece.id);
      else if (command && e.key.toLowerCase() === "z") (e.shiftKey ? redo : undo)();
      else if (command && e.key.toLowerCase() === "y") redo();
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [piece, take, undo, redo]);

  const attempt = async (work: () => Promise<Menu>, done: string) => {
    try {
      onMenu(await work());
      [setNotice(done), setError("")];
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <>
      <section className="stage">
        {village && things.size > 0 && <VillageMap state={state} village={village} brush={brush} shows={shows} />}
      </section>
      <aside>
        <section className="form">
          <h2>Start from</h2>
          <VillagePicker menu={menu} picked={picked} blank onPick={setPicked} />
          <button type="button" onClick={() => { setBrush(null); void open(picked.ref); }}>Open</button>
        </section>
        {village && (
          <section className="form">
            <h2>Your village</h2>
            <div className="keep">
              <input type="text" aria-label="Village name" placeholder="Village name" value={name} onChange={(e) => setName(e.target.value)} />
              <button type="button" disabled={!name.trim()} onClick={() => void attempt(() => saveVillage(name.trim(), toBase(village)), "Saved.")}>Save</button>
              {menu.ownVillages.some((v) => v.name === name) && (
                <button type="button" onClick={() => void attempt(() => remove("villages", name), "Deleted. It stays open here.")}>Delete</button>
              )}
            </div>
            <VillageFiles state={state} village={village} />
            <div className="row">
              <button type="button" disabled={!state.canUndo} onClick={undo}>Undo</button>
              <button type="button" disabled={!state.canRedo} onClick={redo}>Redo</button>
              <button type="button" onClick={() => change((all) => all.map((p) => {
                const own = things.get(keyOf(p));
                return own ? atLevel(p, own, own.top) : p;
              }))}>
                All to the highest level
              </button>
            </div>
            {(error || notice) && <p role={error ? "alert" : "status"}>{error || notice}</p>}
            <button type="button" className="main" onClick={() => onAttack({ name: name.trim() || "Your village", base: toBase(village) })}>Attack this village</button>
          </section>
        )}
        {village && piece && thing && <PiecePanel state={state} village={village} piece={piece} thing={thing} guards={state.guards} icons={icons} />}
        <p className="quiet">Drag a building to move it. Delete removes it, Ctrl+Z undoes. With walls, hold and drag to draw a line.</p>
      </aside>
      {village && (
        <footer>
          <Palette village={village} placeable={placeable} brush={brush} onBrush={(t) => { setBrush(t); setChosen(null); }} />
        </footer>
      )}
    </>
  );
}
