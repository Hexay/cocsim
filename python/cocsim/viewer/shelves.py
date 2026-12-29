"""The villages and armies to choose from: imported, the person's own, and ones made from the game's tables."""
import functools

from cocsim import content
from cocsim.viewer import armies, army_link, guards, saved, settings, village, villages
from cocsim.viewer.roster import roster, suggest

STARTER, EMPTY = "starter", "empty"


class Shelves:
    def __init__(self, version: str):
        self.version = version
        self.index = villages.load_index()
        self.imported = functools.lru_cache(4)(villages.load_villages)

    @functools.cached_property
    def _fixed(self):
        """The part of the menu that never changes."""
        with content.using(self.version):
            return {"villages": [{"townHall": int(t), "names": names} for t, names in self.index["villages"].items()],
                    "replays": [{"name": r["name"], "attacker": r["attacker"], "defender": r["defender"],
                                 "choice": armies.choice_of(r["army"])} for r in self.index["replays"]],
                    "rosters": [{"townHall": t, **(has := roster(t)), "suggested": suggest(has)}
                                for t in range(1, village.HIGHEST + 1)]}

    def menu(self):
        """{"villages": [{"townHall", "names"}], "replays": [{"name", "attacker", "defender", "choice"}],
        "rosters": [{"townHall", ...roster.roster, "suggested": choice}], "ownVillages": [{"name", "townHall"}],
        "ownArmies": [{"name", "attacker", "choice"}]}."""
        return {**self._fixed,
                "ownVillages": [{"name": n, "townHall": saved.load("villages", n)["town_hall"]} for n in saved.names("villages")],
                "ownArmies": [{"name": n, **saved.load("armies", n)} for n in saved.names("armies")]}

    def village(self, chosen):
        """{"name", "base"} of {"type": "imported", "townHall", "index"}, {"type": "own", "name"}, {"type": "starter" or
        "empty", "townHall"} or {"type": "base", "name", "base"}."""
        with content.using(self.version):
            found = self._village(chosen)
            return {**found, "base": settings.opened(found["base"])}

    def _village(self, chosen):
        kind = chosen["type"]
        if kind == "imported":
            return self.imported(int(chosen["townHall"]))[int(chosen["index"])]
        if kind == "own":
            return {"name": chosen["name"], "base": saved.load("villages", chosen["name"])}
        if kind == "base":
            return {"name": str(chosen["name"]), "base": village.check(chosen["base"])}
        make = {STARTER: village.starter, EMPTY: village.empty}[kind]
        return {"name": "Town Hall %d, %s" % (chosen["townHall"], kind), "base": make(int(chosen["townHall"]))}

    def things(self, town_hall):
        with content.using(self.version):
            return {"things": village.things(town_hall), "guards": guards.offered(town_hall)}

    def save(self, shelf, name, value):
        with content.using(self.version):
            if shelf == "villages":
                village.check(value)
            else:
                armies.army(int(value["attacker"]), value["choice"])
        saved.save(shelf, name.strip(), value)

    def delete(self, shelf, name):
        saved.delete(shelf, name)

    def read_link(self, link):
        with content.using(self.version):
            return {"choice": army_link.read(link)}

    def write_link(self, choice):
        with content.using(self.version):
            return {"link": army_link.write(choice)}
