import type { Decision, Layout } from "./api";

interface MindPanelProps {
  layout: Layout;
  decision: Decision | undefined;
  mind: string;
  watched: number | "chosen";
  onWatch: (kind: number | "chosen") => void;
}

export function MindPanel({ layout, decision, mind, watched, onWatch }: MindPanelProps) {
  const title = <h3>{mind}</h3>;
  if (!decision) return <aside className="side">{title}<p>No decision yet.</p></aside>;
  if (!decision.kinds) {
    return <aside className="side">{title}<p>Chose <strong>{layout.kinds[decision.kind]?.label}</strong>. Only a trained policy shows its odds.</p></aside>;
  }
  const order = decision.kinds.map((p, kind) => ({ p, kind })).filter((k) => k.p > 0.001).sort((a, b) => b.p - a.p);
  return (
    <aside className="side">
      {title}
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
      <p>Yellow spots are where it would put {watched === "chosen" ? "its choice" : layout.kinds[watched]?.label}. Bigger is likelier.</p>
    </aside>
  );
}
