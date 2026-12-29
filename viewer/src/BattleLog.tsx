import { useState } from "react";
import type { Menu } from "./api";
import { FileButton } from "./FileButton";

interface BattleLogProps {
  replays: Menu["replays"];
  onWatch: (name: string) => void;
  onPlay: (name: string, replay: unknown) => void;
}

/** Recorded battles, and those saved as a file. */
export function BattleLog({ replays, onWatch, onPlay }: BattleLogProps) {
  const [error, setError] = useState("");
  const read = async (file: File) => {
    try {
      onPlay(file.name.replace(/\.json$/, ""), JSON.parse(await file.text()));
    } catch {
      setError(`${file.name} is not a saved replay.`);
    }
  };
  return (
    <>
      {replays.length === 0 && <p>There are no recorded battles here yet.</p>}
      <ul className="log">
        {replays.map((r) => (
          <li key={r.name}>
            <span><strong>Town Hall {r.attacker} attacks Town Hall {r.defender}</strong><small>{r.name}</small></span>
            <button type="button" className="green" aria-label={`Watch ${r.name}`} onClick={() => onWatch(r.name)}>Watch</button>
          </li>
        ))}
      </ul>
      <FileButton label="Open a saved replay" onOpen={(file) => void read(file)} />
      {error && <p role="alert">{error}</p>}
    </>
  );
}
