import type { GuardsOffer, Placeable } from "./api";
import { GuardsPanel } from "./GuardsPanel";
import { SettingsPanel } from "./SettingsPanel";
import type { VillageState } from "./useVillage";
import { type Piece, type Village, atLevel } from "./village";

interface PiecePanelProps {
  state: VillageState;
  village: Village;
  piece: Piece;
  thing: Placeable;
  guards: GuardsOffer;
  icons: Record<string, string>;
}

const MODES: Record<string, [string, string]> = {
  "X-Bow": ["Ground", "Air and ground"], "Inferno Tower": ["Single target", "Many targets"],
  "Archer Tower": ["Long range", "Fast attack"], Cannon: ["Normal", "Burst"], Mortar: ["Normal", "Burst"],
};

export function PiecePanel({ state, village, piece, thing, guards, icons }: PiecePanelProps) {
  const { alter, change, remove, setGuards } = state;
  const modes = MODES[piece.name] ?? ["Normal", "Other mode"];
  const fixed = thing.class === "Town Hall";
  return (
    <section className="form">
      <h2>{piece.name}</h2>
      {fixed ? <p>Level {piece.level}</p> : (
        <div className="row">
          <label>
            Level
            <input
              type="number" min={1} max={thing.top} value={piece.level}
              onChange={(e) => {
                const level = Math.floor(e.target.valueAsNumber);
                if (level >= 1 && level <= thing.top) alter(piece.id, atLevel(piece, thing, level));
              }}
            />
          </label>
          <button type="button" onClick={() => change((all) => all.map((p) => (p.name === piece.name ? atLevel(p, thing, piece.level) : p)))}>
            Same for every {piece.name}
          </button>
          {thing.modes && (
            <button type="button" aria-pressed={piece.other} onClick={() => alter(piece.id, { other: !piece.other })}>{modes[Number(piece.other)]}</button>
          )}
          <button type="button" onClick={() => remove(piece.id)}>Remove</button>
        </div>
      )}
      <SettingsPanel thing={thing} level={piece.level} settings={piece.settings} onChange={(settings) => alter(piece.id, { settings })} />
      {piece.name === "Clan Castle" && (
        <GuardsPanel offer={guards} level={piece.level} guards={village.guards} icons={icons} onChange={setGuards} />
      )}
    </section>
  );
}
