import { useState } from "react";
import type { Menu } from "./api";

interface StartFormProps {
  menu: Menu;
  onStart: (split: string, index: number, mind: string, seed: number) => void;
}

const SPLITS: Record<string, string> = { test: "Held-out bases", train: "Training bases" };

/** Imported bases are named "source__name@hash". */
const shortName = (name: string) => (name.split("@")[0] ?? name).split("__").pop();

export const MINDS: Record<string, string> = {
  policy: "Trained policy", scripted: "Scripted attacker", random: "Random attacker", person: "You",
};

export function StartForm({ menu, onStart }: StartFormProps) {
  const [base, setBase] = useState(0);
  const [mind, setMind] = useState(menu.minds[0] ?? "person");
  const [seed, setSeed] = useState(1);
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        const chosen = menu.bases[base];
        if (chosen) onStart(chosen.split, chosen.index, mind, seed);
      }}
    >
      <label>
        Base
        <select value={base} onChange={(e) => setBase(Number(e.target.value))}>
          {Object.keys(SPLITS).map((split) => (
            <optgroup key={split} label={SPLITS[split]}>
              {menu.bases.map((b, i) => b.split === split && <option key={i} value={i}>{b.index + 1}. {shortName(b.name)}</option>)}
            </optgroup>
          ))}
        </select>
      </label>
      <label>
        Attacker
        <select value={mind} onChange={(e) => setMind(e.target.value)}>
          {menu.minds.map((m) => <option key={m} value={m}>{MINDS[m] ?? m}</option>)}
        </select>
      </label>
      <label>
        Seed
        <input type="number" min={0} max={2_000_000_000} value={seed} onChange={(e) => setSeed(Number(e.target.value))} />
      </label>
      <button type="submit">Start battle</button>
    </form>
  );
}
