import { useState } from "react";
import { type Choice, type Menu, type Roster, readLink, remove, saveArmy, writeLink } from "./api";

interface ArmyShelfProps {
  menu: Menu;
  roster: Roster;
  choice: Choice;
  onChange: (choice: Choice) => void;
  onMenu: (menu: Menu) => void;
}

/** Armies to take, and ways to keep or share this one. */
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
  const use = (title: string, army: Choice) => {
    onChange(army);
    setNotice(`Now using "${title}".`);
  };
  return (
    <>
      {notice && <p role="status">{notice}</p>}
      <div className="shelf">
        <section>
          <h3>Use an army</h3>
          <button type="button" className="line" onClick={() => use("Suggested army", roster.suggested)}>Suggested army</button>
          {own.map((a) => (
            <div key={a.name} className="pair">
              <button type="button" className="line" onClick={() => { use(a.name, a.choice); setName(a.name); }}>{a.name}</button>
              <button type="button" className="red" aria-label={`Delete ${a.name}`} onClick={() => void attempt(async () => {
                onMenu(await remove("armies", a.name));
                return "Deleted.";
              })}>Delete</button>
            </div>
          ))}
          {recorded.map((r) => <button key={r.name} type="button" className="line" onClick={() => use(r.name, r.choice)}>{r.name} <small>from a real battle</small></button>)}
        </section>
        <div>
          <section>
            <h3>Keep this army</h3>
            <div className="pair">
              <input type="text" aria-label="Army name" placeholder="Army name" value={name} onChange={(e) => setName(e.target.value)} />
              <button type="button" className="green" disabled={!name.trim()} onClick={() => void attempt(async () => {
                onMenu(await saveArmy(name.trim(), { attacker: roster.townHall, choice }));
                return "Saved.";
              })}>Save</button>
            </div>
          </section>
          <section>
            <h3>Army links, as the game makes them</h3>
            <div className="pair">
              <input type="url" aria-label="Army link" placeholder="https://link.clashofclans.com/…" value={link} onChange={(e) => setLink(e.target.value)} />
              <button type="button" className="green" disabled={!link} onClick={() => void attempt(async () => {
                onChange((await readLink(link)).choice);
                return "Army taken from the link.";
              })}>Use link</button>
              <button type="button" onClick={() => void attempt(async () => {
                const made = (await writeLink(choice)).link;
                setLink(made);
                await navigator.clipboard.writeText(made);
                return "Link copied. It opens in the game.";
              })}>Copy link</button>
            </div>
          </section>
        </div>
      </div>
    </>
  );
}
