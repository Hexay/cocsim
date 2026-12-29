import type { Frame, Layout } from "./api";

interface ArmyBarProps {
  layout: Layout;
  /** troop name -> image address, for those with art */
  icons: Record<string, string>;
  frame: Frame;
  chosen: number;
  notice: string;
  onChoose: (kind: number) => void;
  onAbility: (kind: number) => void;
}

const isAbility = (name: string) => name.endsWith("ability");

export function ArmyBar({ layout, icons, frame, chosen, notice, onChoose, onAbility }: ArmyBarProps) {
  return (
    <div className="army">
      {layout.kinds.map((name, kind) => {
        if (kind === 0) return null;
        const ability = isAbility(name);
        const count = frame.left[kind] ?? 0;
        return (
          <button
            key={name}
            title={name}
            className={icons[name] ? "card" : ""}
            type="button"
            aria-pressed={!ability && chosen === kind}
            disabled={ability ? !frame.ready[kind] : count === 0}
            onClick={() => (ability ? onAbility(kind) : onChoose(kind))}
          >
            {icons[name] ? <img src={icons[name]} alt={name} /> : name}
            {!ability && <b>{count}</b>}
          </button>
        );
      })}
      <p role="status">{notice || "Pick a troop or spell, then click the map."}</p>
    </div>
  );
}
