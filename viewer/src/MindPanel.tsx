import type { Decision, Layout } from "./api";

interface MindPanelProps {
  layout: Layout;
  decision: Decision | undefined;
  mind: string;
  watched: number | "chosen";
  onWatch: (kind: number | "chosen") => void;
}

export function MindPanel({ layout, decision, mind, watched, onWatch }: MindPanelProps) {
  if (!decision) return <p className="quiet">No decision yet.</p>;
  if (!decision.kinds) {
    return <p>{mind} chose <strong>{layout.kinds[decision.kind]?.label}</strong>. Only a trained policy shows its odds.</p>;
  }
  const order = decision.kinds.map((p, kind) => ({ p, kind })).filter((k) => k.p > 0.001).sort((a, b) => b.p - a.p);
  return (
    <>
      <ul className="odds">
        {order.map(({ p, kind }) => (
          <li key={kind}>
            <button
              type="button"
              aria-pressed={watched === kind}
              className={kind === decision.kind ? "chosen" : ""}
              onClick={() => onWatch(watched === kind ? "chosen" : kind)}
            >
              <span>{layout.kinds[kind]?.label}</span>
              <span>{(p * 100).toFixed(p < 0.1 ? 1 : 0)}%</span>
              <i style={{ width: `${p * 100}%` }} />
            </button>
          </li>
        ))}
      </ul>
      {decision.value !== null && (
        <p>
          Expects <strong>{(decision.value + decision.score).toFixed(2)}</strong> of 4 points by the end, from{" "}
          {decision.score.toFixed(2)} now. A star is 1 point, full destruction another.
        </p>
      )}
      <p className="quiet">Yellow spots are where it would put {watched === "chosen" ? "its choice" : layout.kinds[watched]?.label}. Bigger is likelier.</p>
    </>
  );
}
