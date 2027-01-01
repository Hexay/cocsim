import type { GuardsOffer, Placeable } from "./api";
import { GuardsPanel } from "./GuardsPanel";
import { SettingsPanel } from "./SettingsPanel";
import { Stepper } from "./Stepper";
import type { VillageState } from "./useVillage";
import { type Piece, type Village, atLevel, spaced } from "./village";

interface PiecePanelProps {
  state: VillageState;
  village: Village;
  piece: Piece;
  thing: Placeable;
  guards: GuardsOffer;
}

const MODES: Record<string, [string, string]> = {
  "X-Bow": ["Ground", "Air and ground"], "Inferno Tower": ["Single target", "Many targets"],
  "Archer Tower": ["Long range", "Fast attack"], Cannon: ["Normal", "Burst"], Mortar: ["Normal", "Burst"],
  "Multi Gear Tower": ["Long range", "Fast attack"], "Skeleton Trap": ["Ground", "Air"],
};
const SIDES = [false, true];

/** Everything about one building, shown beside it. */
export function PiecePanel({ state, village, piece, thing, guards }: PiecePanelProps) {
  const { alter, change, remove, setGuards } = state;
  const modes = MODES[piece.name] ?? ["Normal", "Other mode"];
  const fixed = thing.class === "Town Hall";
  const alike = village.pieces.filter((p) => p.name === piece.name);
  return (
    <>
      <h3>{spaced(piece.name)}</h3>
      {fixed || thing.top === 1 ? <p>Level {piece.level}</p> : <Stepper label="Level" value={piece.level} max={thing.top} onChange={(level) => alter(piece.id, atLevel(piece, thing, level))} />}
      {alike.some((p) => p.level !== piece.level) && (
        <button type="button" onClick={() => change((all) => all.map((p) => (p.name === piece.name ? atLevel(p, thing, piece.level) : p)))}>
          All {alike.length} to level {piece.level}
        </button>
      )}
      {thing.modes && (
        <div className="tabs" role="group" aria-label="Mode">
          {SIDES.map((other) => (
            <button key={String(other)} type="button" aria-pressed={piece.other === other} onClick={() => alter(piece.id, { other })}>{modes[Number(other)]}</button>
          ))}
        </div>
      )}
      <SettingsPanel thing={thing} level={piece.level} settings={piece.settings} onChange={(settings) => alter(piece.id, { settings })} />
      {piece.name === "Clan Castle" && <GuardsPanel offer={guards} level={piece.level} guards={village.guards} onChange={setGuards} />}
      {!fixed && <button type="button" className="danger" onClick={() => remove(piece.id)}>Remove</button>}
    </>
  );
}
