"""Random battles that mix troops, heroes, spells and defenses: none may raise `Unsupported`."""
import random
from concurrent.futures import ThreadPoolExecutor

import pytest
from cocsim import Unsupported, content
from test_coverage import _battle, _buildings, _crafted, _spells, _tap, _traps, _troops

BATTLES = 40
EDGE = 1.5, 42.5


class Mixer:
    """Draws battles from everything the tables list."""

    def __init__(self, scenario):
        self.scenario = scenario
        self.levels = {n: len(r) for t in ("characters", "spells", "heroes", "pets", "character_items")
                       for n, r in content.table(t).items()}
        troops = list(_troops(scenario))
        self.sieges = [n for n, s in troops if s["army"].get("sieges")]
        self.units = [n for n, s in troops if not s["army"].get("sieges")]
        self.donated = [n for n in self.units if not content.table("characters")[n][0].get("Squad")]
        self.spells = [n for n, _ in _spells(scenario)]
        self.heroes = [n for n in content.table("heroes") if not n.startswith("BB ")]
        self.pets = [n for n, r in content.table("pets").items() if not r[0].get("Deprecated")]
        self.gear = {h: [n for n, r in content.table("character_items").items()
                         if h in str(r[0].get("AllowedCharacters") or "").split(";")
                         and not n.startswith("UNUSED") and not r[0].get("Deprecated")] for h in self.heroes}
        self.buildings = [s["base"]["buildings"][-1] for f in (_buildings, _crafted) for _, s in f(scenario)]
        self.traps = [s["base"]["traps"][-1] for _, s in _traps(scenario)]

    def battle(self, seed):
        r = random.Random(seed)
        along = r.uniform(2, 42)
        side = r.choice([(EDGE[0], along), (along, EDGE[0]), (EDGE[1], along), (along, EDGE[1])])
        units = {u: r.randint(1, 8) for u in r.sample(self.units, r.randint(2, 6))}
        cast = r.sample(self.spells, r.randint(1, 5))
        army = {"units": [{"unit": u, "count": n} for u, n in units.items()],
                "spells": [{"spell": s, "count": 2} for s in cast], "spell_levels": {s: self.levels[s] for s in cast},
                "troop_levels": {u: r.choice([self.levels[u], r.randint(1, self.levels[u])]) for u in units}}
        plan = {"seed": r.randrange(1 << 30), "deploys": [], "heroes": [], "abilities": []}
        for u, n in units.items():
            plan["deploys"] += [_tap(r.randint(0, 25_000), *(min(43, max(1, v + r.uniform(-1, 1))) for v in side), unit=u)
                                for _ in range(n)]
        plan["spells"] = [_tap(r.randint(1000, 60_000), r.uniform(6, 38), r.uniform(6, 38), spell=s) for s in cast * 2]
        if r.random() < 0.5:
            siege = r.choice(self.sieges)
            army["sieges"] = [{"unit": siege, "count": 1}]
            army["troop_levels"][siege] = self.levels[siege]
            army["clan_castle"] = {"units": self._donated(r, 1), "capacity": 100}
            plan["deploys"].append(_tap(r.randint(0, 9000), *side, unit=siege))
        self._heroes(r, army, plan, side)
        for rows in (plan["deploys"], plan["heroes"], plan["abilities"], plan["spells"]):
            rows.sort(key=lambda e: e["t_ms"])
        return self._defenses(r, _battle(self.scenario, army, plan))

    def _donated(self, r, count):
        return [{"unit": u, "level": self.levels[u], "count": count} for u in r.sample(self.donated, 2)]

    def _heroes(self, r, army, plan, side):
        heroes = r.sample(self.heroes, r.randint(0, 4))
        army["heroes"] = []
        for hero, pet in zip(heroes, r.sample(self.pets, len(heroes))):
            gear = r.sample(self.gear[hero], min(2, len(self.gear[hero])))
            army["heroes"].append({"hero": hero, "level": self.levels[hero], "pet": {"name": pet, "level": self.levels[pet]},
                                   "equipment": [{"name": g, "level": self.levels[g]} for g in gear]})
            t = r.randint(0, 12_000)
            plan["heroes"].append(_tap(t, *side, hero=hero))
            plan["abilities"].append({"t_ms": t + r.randint(2000, 40_000), "hero": hero})

    def _defenses(self, r, battle):
        base = battle["base"]
        base["buildings"] = base["buildings"] + [{**r.choice(self.buildings), "x": 9, "y": 21}]
        base["traps"] = base.get("traps", []) + [{**r.choice(self.traps), "x": 9, "y": y} for y in (15, 24)]
        base["clan_castle"] = self._donated(r, 2)
        hero = r.choice(self.heroes)
        base["heroes"] = [{"hero": hero, "level": self.levels[hero], "x": 12, "y": 21}]
        return battle


@pytest.fixture
def battles(simulator, scenario):
    with content.using(simulator.version):
        mixer = Mixer(scenario)
        return [mixer.battle(seed) for seed in range(BATTLES)]


def test_mixed_battles_play(simulator, battles):
    def play(seed):
        try:
            simulator.run(battles[seed])
        except Unsupported as e:
            return seed, str(e)
        return None
    with ThreadPoolExecutor(4) as pool:
        failed = dict(filter(None, pool.map(play, range(BATTLES))))
    assert not failed


def test_a_battle_does_not_depend_on_the_one_before(simulator, battles):
    first = [simulator.run(b, digest=True).raw["digest"] for b in battles[:3]]
    again = [simulator.run(b, digest=True).raw["digest"] for b in reversed(battles[:3])]
    assert first == again[::-1]
