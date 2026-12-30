import { useState } from "react";
import { Icon } from "./Icon";
import { Base, type Menu, remove, saveVillage } from "./api";
import { firstOf } from "./bases";
import { save } from "./clip";
import { FileButton } from "./FileButton";
import { Option } from "./Option";
import { Popover } from "./Popover";
import type { VillageState } from "./useVillage";
import { type Village, atLevel, keyOf, toBase } from "./village";
import { VillageWindow } from "./VillageWindow";

interface VillageBarProps {
  menu: Menu;
  state: VillageState;
  village: Village;
  onMenu: (menu: Menu) => void;
  /** another village is there now */
  onOpen: () => void;
}

/** The village as a whole: its name, keeping it, and opening another. */
export function VillageBar({ menu, state, village, onMenu, onOpen }: VillageBarProps) {
  const { things, name, setName, error, setError, open, show, change, undo, redo } = state;
  const [notice, setNotice] = useState("");
  const [opening, setOpening] = useState(false);
  const attempt = async (work: () => Promise<Menu>, done: string) => {
    try {
      onMenu(await work());
      [setNotice(done), setError("")];
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  const opened = () => {
    setNotice("");
    setOpening(false);
    onOpen();
  };
  const read = async (file: File) => {
    try {
      const json: unknown = JSON.parse(await file.text());
      show(Base.parse(json !== null && typeof json === "object" && "base" in json ? json.base : json), file.name.replace(/\.json$/, ""));
    } catch {
      setError(`${file.name} is not a village.`);
    }
    opened();
  };
  const raise = () => change((all) => all.map((p) => {
    const thing = things.get(keyOf(p));
    return thing ? atLevel(p, thing, thing.top) : p;
  }));
  const file = () => save(new Blob([JSON.stringify(toBase(village), null, 1)], { type: "application/json" }), `${name || "village"}.json`);
  return (
    <div className="plate">
      <div className="row">
        <button type="button" onClick={() => setOpening(true)}>Open…</button>
        <input type="text" aria-label="Village name" placeholder="Name this village" value={name} onChange={(e) => setName(e.target.value)} />
        <button type="button" disabled={!name.trim()} onClick={() => void attempt(() => saveVillage(name.trim(), toBase(village)), "Saved.")}>Save</button>
        <button type="button" className="round" aria-label="Undo" title="Undo (Ctrl+Z)" disabled={!state.canUndo} onClick={undo}><Icon name="undo" /></button>
        <button type="button" className="round" aria-label="Redo" title="Redo (Ctrl+Y)" disabled={!state.canRedo} onClick={redo}><Icon name="redo" /></button>
        <Popover label="More">
          {(close) => (
            <>
              <Option title="All to the highest level" text={`The most Town Hall ${village.townHall} allows.`} onClick={() => { close(); raise(); }} />
              <Option title="Export" text="Save the village as a file." onClick={() => { close(); file(); }} />
              {menu.ownVillages.some((v) => v.name === name) && (
                <Option title="Delete" text="From your saved villages. It stays open." onClick={() => { close(); void attempt(() => remove("villages", name), "Deleted. It stays open here."); }} />
              )}
            </>
          )}
        </Popover>
      </div>
      {(error || notice) && <p role={error ? "alert" : "status"}>{error || notice}</p>}
      {opening && (
        <VillageWindow
          title="Open a village" action="Open" menu={menu} first={firstOf(menu, village.townHall)} draft={null} blank
          extra={<FileButton label="Import a file" onOpen={(f) => void read(f)} />} onClose={() => setOpening(false)}
          onChoose={({ ref }) => { void open(ref); opened(); }}
        />
      )}
    </div>
  );
}
