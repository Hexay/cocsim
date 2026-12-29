import { Base } from "./api";
import { save } from "./clip";
import type { VillageState } from "./useVillage";
import { type Village, toBase } from "./village";

interface VillageFilesProps {
  state: VillageState;
  village: Village;
}

/** The village as a file, out and in. */
export function VillageFiles({ state: { name, show, setError }, village }: VillageFilesProps) {
  const read = async (file: File) => {
    try {
      const json: unknown = JSON.parse(await file.text());
      const scenario = json !== null && typeof json === "object" && "base" in json ? json.base : json;
      show(Base.parse(scenario), file.name.replace(/\.json$/, ""));
    } catch {
      setError(`${file.name} is not a village.`);
    }
  };
  return (
    <div className="row">
      <button type="button" onClick={() => save(new Blob([JSON.stringify(toBase(village), null, 1)], { type: "application/json" }), `${name || "village"}.json`)}>
        Export
      </button>
      <label className="file">
        Import
        <input type="file" accept=".json" onChange={(e) => { if (e.target.files?.[0]) void read(e.target.files[0]); e.target.value = ""; }} />
      </label>
    </div>
  );
}
