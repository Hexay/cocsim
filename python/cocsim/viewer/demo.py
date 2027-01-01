"""The data of the demo site, which plays battles in the page with no server: docs/demo.md.
`python -m cocsim.viewer.demo FOLDER` writes tables.json, menu.json, radii.json and a file per Town Hall."""
import argparse
import json
from pathlib import Path

import cocsim
from cocsim import content
from cocsim.replay.inputs import session_input
from cocsim.tables import build_tables
from cocsim.viewer import armies, settings, village
from cocsim.viewer.attack import Attack, landing_line
from cocsim.viewer.game import Game
from cocsim.viewer.roster import roster, suggest

SEED = 1
HALLS = range(1, village.HIGHEST + 1)


def menu() -> dict:
    """What Shelves.menu gives, without anything of the person who builds the site."""
    return {"minds": ["person", "auto"], "villages": [], "replays": [], "ownVillages": [], "ownArmies": [],
            "rosters": [{"townHall": t, **(has := roster(t)), "suggested": suggest(has)} for t in HALLS]}


def radii() -> dict[int, list[float]]:
    """spell -> how far it reaches at each level, in tiles."""
    ids = content.ids("spells")
    return {ids[name]: [(r.get("Radius") or 0) / 100 for r in rows]
            for name, rows in content.table("spells").items() if name in ids}


def battle(town_hall: int) -> dict:
    return {"base": settings.opened(village.starter(town_hall)), "army": armies.army(town_hall, suggest(roster(town_hall))),
            "plan": {"seed": SEED}}


def hall(simulator, town_hall: int) -> dict:
    """{"input": the engine's, "layout": Game.layout, "cards": [{"count", "siege", "strength"}] as the layout's kinds,
    "line": where the automatic attacker lands}."""
    fight = battle(town_hall)
    attack = Attack.on_village(simulator, fight["base"], fight["army"], SEED)
    doc, start = simulator.opening(fight)
    return {"input": {**session_input(doc), "start": start},
            "layout": Game(attack, None, "Town Hall %d" % town_hall).layout(),
            "cards": [{"count": k.count, "siege": k.method == "deploy" and armies.is_siege(k.id), "strength": s}
                      for k, s in zip(attack.kinds, attack.strength)],
            "line": landing_line(attack)}


def write(simulator, folder: Path):
    folder.mkdir(parents=True, exist_ok=True)

    def put(name, value):
        (folder / name).write_text(json.dumps(value, separators=(",", ":")))
    with content.using(simulator.version):
        put("tables.json", build_tables())
        put("menu.json", menu())
        put("radii.json", radii())
        for town_hall in HALLS:
            put("hall%d.json" % town_hall, hall(simulator, town_hall))


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description="Writes the demo site's data")
    ap.add_argument("folder", type=Path)
    write(cocsim.Simulator(), ap.parse_args().folder)
