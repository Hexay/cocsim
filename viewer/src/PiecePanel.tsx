import type { Placeable } from "./api";
import type { VillageState } from "./useVillage";
import type { Piece } from "./village";

interface PiecePanelProps {
  state: VillageState;
  piece: Piece;
  thing: Placeable;
}

const MODES: Record<string, [string, string]> = {
  "X-Bow": ["Ground", "Air and ground"], "Inferno Tower": ["Single target", "Many targets"],
  "Archer Tower": ["Long range", "Fast attack"], Cannon: ["Normal", "Burst"], Mortar: ["Normal", "Burst"],
};

export function PiecePanel({ state: { alter, change, remove }, piece, thing }: PiecePanelProps) {
  const modes = MODES[piece.name] ?? ["Normal", "Other mode"];
  const fixed = thing.class === "Town Hall";
  return (
    <section>
      <h2>{piece.name}</h2>
      {fixed ? <p>Level {piece.level}</p> : (
        <div className="row">
          <label>
            Level
            <input
              type="number" min={1} max={thing.top} value={piece.level}
              onChange={(e) => {
                const level = e.target.valueAsNumber;
                if (level >= 1 && level <= thing.top) alter(piece.id, { level: Math.floor(level) });
              }}
            />
          </label>
          <button type="button" onClick={() => change((all) => all.map((p) => (p.name === piece.name ? { ...p, level: piece.level } : p)))}>
            Same for every {piece.name}
          </button>
          {thing.modes && (
            <button type="button" aria-pressed={piece.other} onClick={() => alter(piece.id, { other: !piece.other })}>{modes[Number(piece.other)]}</button>
          )}
          <button type="button" onClick={() => remove(piece.id)}>Remove</button>
        </div>
      )}
    </section>
  );
}
