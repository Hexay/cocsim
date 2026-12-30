import { type ReactNode, useEffect, useRef, useState } from "react";
import type { Menu, Placeable } from "./api";
import type { Shows } from "./Arena";
import { Palette } from "./Palette";
import { PiecePanel } from "./PiecePanel";
import type { VillageState } from "./useVillage";
import { keyOf } from "./village";
import { VillageBar } from "./VillageBar";
import { type Carrier, VillageMap } from "./VillageMap";

interface VillagePageProps {
  menu: Menu;
  state: VillageState;
  shows: Shows;
  top: ReactNode;
  onMenu: (menu: Menu) => void;
}

const FIRST = { type: "starter", townHall: 9 } as const;

export function VillagePage({ menu, state, shows, top, onMenu }: VillagePageProps) {
  const { village, things, placeable, chosen, setChosen, open, remove, undo, redo } = state;
  const [brush, setBrush] = useState<Placeable | null>(null);
  const carrier = useRef<Carrier>(null);
  const piece = village?.pieces.find((p) => p.id === chosen);
  const thing = piece && things.get(keyOf(piece));

  useEffect(() => {
    if (!village) void open(FIRST);
    // only when the page opens: the setup window may be opening another village
  }, []);

  useEffect(() => {
    const press = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement || e.target instanceof HTMLSelectElement) return;
      const command = e.ctrlKey || e.metaKey;
      if (e.key === "Escape") setBrush(null);
      else if ((e.key === "Delete" || e.key === "Backspace") && piece && piece.name !== "Town Hall") remove(piece.id);
      else if (command && e.key.toLowerCase() === "z") (e.shiftKey ? redo : undo)();
      else if (command && e.key.toLowerCase() === "y") redo();
      else return;
      e.preventDefault();
    };
    window.addEventListener("keydown", press);
    return () => window.removeEventListener("keydown", press);
  }, [piece, remove, undo, redo]);

  return (
    <>
      <section className="stage">
        {village && things.size > 0 && (
          <VillageMap ref={carrier} state={state} village={village} brush={brush} shows={shows}>
            {piece && thing && <PiecePanel key={piece.id} state={state} village={village} piece={piece} thing={thing} guards={state.guards} />}
          </VillageMap>
        )}
      </section>
      <div className="hud">
        {village && <VillageBar menu={menu} state={state} village={village} onMenu={onMenu} onOpen={() => setBrush(null)} />}
        {top}
        {village && (
          <div className="dock">
            <p className="hint">{brush ? `Click the map to place: ${brush.name}. Escape stops.${brush.name === "Wall" ? " Hold and drag for a line." : ""}` : "Drag a card onto the map, or click it and then the map. Drag a building to move it, click it to change it."}</p>
            <Palette
              village={village} placeable={placeable} brush={brush}
              dragOf={(t) => ({
                move: (x, y) => carrier.current?.carry(t, x, y) ?? false,
                drop: () => carrier.current?.drop(),
                cancel: () => carrier.current?.cancel(),
              })}
              onBrush={(t) => { setBrush(t); setChosen(null); }}
            />
          </div>
        )}
      </div>
    </>
  );
}
