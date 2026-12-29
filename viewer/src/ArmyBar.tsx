import type { Frame, Kind, Layout } from "./api";

interface ArmyBarProps {
  layout: Layout;
  /** "table/name" -> image address, for those with art */
  icons: Record<string, string>;
  frame: Frame;
  /** the card in hand, or null when the battle is only watched */
  chosen: number | null;
  /** abilities can be used at any moment, as when an attack is planned */
  anyAbility: boolean;
  notice: string;
  onChoose: (kind: number) => void;
  onAbility: (kind: number) => void;
}

const iconOf = (kind: Kind) => `${kind.method === "ability" ? "ability" : kind.table}/${kind.name}`;

export function ArmyBar({ layout, icons, frame, chosen, anyAbility, notice, onChoose, onAbility }: ArmyBarProps) {
  const watching = chosen === null;
  return (
    <div className="army">
      {layout.kinds.map((kind, i) => {
        const ability = kind.method === "ability";
        if (kind.method === "wait" || (ability && watching)) return null;
        const icon = icons[iconOf(kind)];
        const count = frame.left[i] ?? 0;
        return (
          <button
            key={i}
            title={kind.castle ? `${kind.label}, from the Clan Castle` : kind.label}
            className={`${icon ? "card" : ""} ${kind.castle ? "castle" : ""}`}
            type="button"
            aria-pressed={!ability && chosen === i}
            disabled={ability ? !anyAbility && !frame.ready[i] : count === 0 || (!watching && kind.method === "carried")}
            onClick={() => { if (!watching) (ability ? onAbility : onChoose)(i); }}
          >
            {icon ? <img src={icon} alt={kind.label} /> : kind.label}
            {!ability && <b>{count}</b>}
          </button>
        );
      })}
      {!watching && <p role="status">{notice || "Pick a troop or spell, then click the map."}</p>}
    </div>
  );
}
