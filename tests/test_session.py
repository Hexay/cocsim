"""Stepped, forked and re-run battles must be the battle `run` plays: equal digests, equal battles."""
import json
import random
from concurrent.futures import ThreadPoolExecutor

import pytest
from cocsim import content
from cocsim.replay.build import KINDS, to_doc
from cocsim.replay.commands import CAST_SPELL, DEPLOY, HERO_ABILITY, HERO_DEPLOY, UNIT_ABILITY, tick
from cocsim.session import FIELDS, TILE
from conftest import EXAMPLE
from test_mixed import BATTLES, Mixer

KING = 28_000_000


@pytest.fixture(scope="module")
def mixer(simulator):
    with content.using(simulator.version):
        return Mixer(json.loads(EXAMPLE.read_text()))


def digest(simulator, battle):
    return simulator.run(battle, digest=True).raw["digest"]


def play(session, sizes=(1, 7, 31, 200)):
    r = random.Random(1)
    while not session.observe()["over"]:
        session.step(r.choice(sizes))
    return session.summary()["digest"]


def act(session, command):
    ct, c = command["ct"], command["c"]
    if ct == DEPLOY:
        return session.deploy(c["d"], c["x"], c["y"], castle=c["a"])
    if ct == CAST_SPELL:
        return session.spell(c["d"], c["x"], c["y"], castle="dl" in c)
    if ct == HERO_DEPLOY:
        return session.hero(c["d"], c["x"], c["y"])
    assert ct in (HERO_ABILITY, UNIT_ABILITY)
    return session.ability(c["d"])


def replayed(simulator, battle):
    """`battle` with its plan's taps given as actions, played to the end."""
    with content.using(simulator.version):
        doc = to_doc(battle["base"], battle["army"], battle["plan"])
    empty = {k: v for k, v in battle["plan"].items() if k not in KINDS}
    session = simulator.reset({**battle, "plan": empty}, digest=True)
    refused = []
    for command in (c for c in doc["cmd"] if "d" in c["c"]):
        session.step(tick(command) - session.sub)
        why = act(session, command)
        if why:
            refused.append(why)
    return session, refused


def test_steps_of_any_length(simulator, scenario):
    assert play(simulator.reset(scenario, digest=True)) == digest(simulator, scenario)


def test_actions_equal_the_plan(simulator, scenario):
    session, refused = replayed(simulator, scenario)
    raw = simulator.run(scenario, digest=True).raw
    assert play(session) == raw["digest"]
    # the plan uses the King's ability after his death: `run` declines what the session refuses
    dead = "hero ability command: declined: not a live hero"
    assert refused == ["ability"] and raw["ticks"][dead] == session.summary()["ticks"].get(dead, 0) + 1


@pytest.mark.parametrize("part", range(4))
def test_mixed_battles(simulator, mixer, part):
    def check(seed):
        with content.using(simulator.version):
            battle = mixer.battle(seed)
        expected = digest(simulator, battle)
        assert play(simulator.reset(battle, digest=True)) == expected, seed
        session, _ = replayed(simulator, battle)
        # what a session refuses, `run` drops or declines
        assert play(session) == expected, seed
        assert digest(simulator, session.replay()) == expected, seed
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(check, range(part, BATTLES, 4)))


def test_forks_are_independent(simulator, scenario):
    whole = digest(simulator, scenario)
    session = simulator.reset(scenario, digest=True)
    session.step(900)
    forks = [session.fork() for _ in range(3)]
    assert forks[0].surrender() is None
    while not all(f.observe()["over"] for f in (session, *forks)):
        for f in (session, *forks):
            f.step(50)
    ends = [f.summary() for f in (session, *forks)]
    assert ends[1]["over"][1] == "surrender" and ends[1]["digest"] != whole
    assert ends[0]["digest"] == ends[2]["digest"] == ends[3]["digest"] == whole
    assert digest(simulator, forks[0].replay()) == ends[1]["digest"]


def test_forks_move_between_threads(simulator, scenario):
    session = simulator.reset(scenario, digest=True)
    session.step(700)
    with ThreadPoolExecutor(4) as pool:
        ends = list(pool.map(play, [session.fork() for _ in range(4)]))
        # one battle, each step wherever the pool runs it
        while not session.observe()["over"]:
            pool.submit(session.step, 97).result()
    assert all(e == digest(simulator, scenario) for e in [*ends, session.summary()["digest"]])


def test_observing_changes_nothing(simulator, scenario):
    session = simulator.reset(scenario, digest=True)
    while not session.observe(reveal_all=True)["over"]:
        session.observe()
        session.step(20)
    assert session.summary()["digest"] == digest(simulator, scenario)


def test_refusals(simulator, scenario):
    scenario["plan"] = {"seed": 3}
    session = simulator.reset(scenario)
    dragon = content_id(simulator, "characters", "Dragon")
    x, y = 3 * TILE, 21 * TILE
    count = dict(session.observe()["army"]["units"])[dragon]
    assert session.deploy(dragon, 21 * TILE, 21 * TILE) == "tile"
    assert session.deploy(dragon, -1, 0) == "tile"
    assert session.deploy(4_000_001, x, y) == "army"
    assert session.ability(KING) == "ability"
    assert [session.deploy(dragon, x, y) for _ in range(count + 1)] == [None] * count + ["army"]
    session.surrender()
    session.step(1)
    assert session.observe()["over"] == "surrender" and session.deploy(dragon, x, y) == "over"
    assert session.step(10) == 0


def content_id(simulator, table, name):
    with content.using(simulator.version):
        return content.ids(table)[name]


def rows(observation, name):
    return [dict(zip(FIELDS[name], r)) for r in observation[name]]


def test_hidden_things_are_hidden(simulator, scenario):
    scenario["plan"] = {"seed": 3}
    scenario["base"]["traps"] = [{"name": "Seeking Air Mine", "level": 1, "x": 5, "y": 5}]
    session = simulator.reset(scenario)
    tesla = content_id(simulator, "buildings", "Hidden Tesla")
    seen, full = session.observe(), session.observe(reveal_all=True)
    assert not seen["traps"] and len(full["traps"]) == 1
    assert "hidden" not in seen and len(full["hidden"]) == 2
    assert not [b for b in rows(seen, "buildings") if b["data"] == tesla]
    assert len([b for b in rows(full, "buildings") if b["data"] == tesla]) == 2
    assert len(full["buildings"]) == len(seen["buildings"]) + 2


def test_what_an_invisibility_spell_cloaks(simulator, scenario):
    scenario["plan"] = {"seed": 3}
    scenario["army"]["spells"] = [{"spell": "Invisibility", "level": 1, "count": 1}]
    session = simulator.reset(scenario)
    target = rows(session.observe(), "buildings")[0]
    assert not target["invisible"]
    assert session.spell(content_id(simulator, "spells", "Invisibility"), target["x"], target["y"]) is None
    session.step(120)
    assert target["id"] in [b["id"] for b in rows(session.observe(), "buildings") if b["invisible"]]


def test_observation_follows_the_battle(simulator, scenario):
    scenario["plan"] = {"seed": 3}
    session = simulator.reset(scenario)
    start = session.observe()
    assert start["time_left"] is None and all(u["team"] == 1 for u in rows(start, "units"))
    dragon = content_id(simulator, "characters", "Dragon")
    assert session.deploy(dragon, 3 * TILE, 21 * TILE) is None
    session.step(1)
    now = session.observe()
    unit, = (u for u in rows(now, "units") if u["team"] == 0)
    assert unit["data"] == dragon and 0 < unit["hp"] <= unit["max_hp"]
    assert abs(unit["x"] - 3 * TILE) < TILE and abs(unit["y"] - 21 * TILE) < TILE
    assert 170 < now["time_left"] * 0.016 <= 180
    assert dict(now["army"]["units"])[dragon] == dict(start["army"]["units"])[dragon] - 1


@pytest.mark.parametrize("castle", [False, True])
def test_recalled_units_are_placed_again(simulator, scenario, castle):
    recall = {"spell": "Recall", "level": 1, "count": 1}
    scenario["plan"] = {"seed": 3}
    scenario["army"]["spells"] = [] if castle else [recall]
    scenario["army"]["clan_castle"] = {"units": [recall] if castle else [], "capacity": 0}
    session = simulator.reset(scenario, digest=True)
    x, y, there = 3 * TILE, 21 * TILE, 30 * TILE
    assert session.deploy(content_id(simulator, "characters", "Dragon"), x, y) is None
    session.step(120)
    assert session.redeploy(0, x, there, castle=castle) == "army"
    unit, = (u for u in rows(session.observe(), "units") if u["team"] == 0)
    assert session.spell(content_id(simulator, "spells", "Recall"), unit["x"], unit["y"], castle=castle) is None
    session.step(120)
    seen = session.observe()
    assert rows(seen, "recalled") == [{"list": 0, "castle": int(castle), "unit": unit["id"]}]
    assert [u["id"] for u in rows(seen, "units") if u["recalled"]] == [unit["id"]]
    assert session.redeploy(0, 21 * TILE, 21 * TILE, castle=castle) == "tile"
    assert session.redeploy(0, x, there, castle=not castle) == "army"
    assert [session.redeploy(0, x, there, castle=castle) for _ in range(2)] == [None, "army"]
    session.step(1)
    seen = session.observe()
    again, = (u for u in rows(seen, "units") if u["team"] == 0)
    assert not seen["recalled"] and not again["recalled"] and (again["x"], again["y"]) == (x, there)
    assert play(session) == digest(simulator, session.replay())
