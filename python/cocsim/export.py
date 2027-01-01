"""A battle as the files the engine itself reads, for the WebAssembly build (docs/wasm.md) and `cocsim-battle`."""
import json
from pathlib import Path

from cocsim import content
from cocsim.replay.inputs import session_input
from cocsim.tables import build_tables


def export(simulator, battle, folder, name):
    """Writes `folder`/tables.json, the same for every battle of a content version, and `folder`/`name`.json."""
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    doc, start = simulator.opening(battle)
    with content.using(simulator.version):
        (folder / "tables.json").write_text(json.dumps(build_tables()))
        path = folder / (name + ".json")
        path.write_text(json.dumps({**session_input(doc), "start": start}))
    return path
