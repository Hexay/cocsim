import { useState } from "react";
import { type Choice, type Menu, type Roster, readLink, remove, saveArmy, writeLink } from "./api";

interface ArmyShelfProps {
  menu: Menu;
  roster: Roster;
  choice: Choice;
  onChange: (choice: Choice) => void;
  onMenu: (menu: Menu) => void;
}

/** Fills in an army from elsewhere, and keeps or shares the one there is. */
export function ArmyShelf({ menu, roster, choice, onChange, onMenu }: ArmyShelfProps) {
  const [name, setName] = useState("");
  const [link, setLink] = useState("");
  const [notice, setNotice] = useState("");
  const own = menu.ownArmies.filter((a) => a.attacker === roster.townHall);
  const recorded = menu.replays.filter((r) => r.attacker === roster.townHall);
  const attempt = async (work: () => Promise<string>) => {
    try {
      setNotice(await work());
    } catch (e) {
      setNotice(e instanceof Error ? e.message : String(e));
    }
  };
  const fill = (value: string) => {
    const [from, which] = [value.slice(0, 3), value.slice(4)];
    const found = from === "own" ? own.find((a) => a.name === which) : recorded.find((r) => r.name === which);
    onChange(found?.choice ?? roster.suggested);
    setName(from === "own" ? which : "");
  };
  return (
    <>
      <label>
        Army
        <select value="" onChange={(e) => fill(e.target.value)}>
          <option value="" disabled>Fill in…</option>
          <option value="suggested">Suggested army</option>
          {own.length > 0 && <optgroup label="Yours">{own.map((a) => <option key={a.name} value={`own:${a.name}`}>{a.name}</option>)}</optgroup>}
          {recorded.length > 0 && (
            <optgroup label="From real battles">{recorded.map((r) => <option key={r.name} value={`rec:${r.name}`}>{r.name}</option>)}</optgroup>
          )}
        </select>
      </label>
      <details>
        <summary>Save, or use an army link</summary>
        <div className="keep">
          <input type="text" aria-label="Army name" placeholder="Army name" value={name} onChange={(e) => setName(e.target.value)} />
          <button type="button" disabled={!name.trim()} onClick={() => void attempt(async () => {
            onMenu(await saveArmy(name.trim(), { attacker: roster.townHall, choice }));
            return "Saved.";
          })}>Save</button>
          {own.some((a) => a.name === name) && (
            <button type="button" onClick={() => void attempt(async () => {
              onMenu(await remove("armies", name));
              setName("");
              return "Deleted.";
            })}>Delete</button>
          )}
        </div>
        <div className="keep">
          <input type="url" aria-label="Army link" placeholder="https://link.clashofclans.com/…" value={link} onChange={(e) => setLink(e.target.value)} />
          <button type="button" disabled={!link} onClick={() => void attempt(async () => {
            onChange((await readLink(link)).choice);
            return "Army taken from the link.";
          })}>Use</button>
          <button type="button" onClick={() => void attempt(async () => {
            const made = (await writeLink(choice)).link;
            setLink(made);
            await navigator.clipboard.writeText(made);
            return "Link copied. It opens in the game.";
          })}>Copy link</button>
        </div>
        {notice && <p role="status">{notice}</p>}
      </details>
    </>
  );
}
