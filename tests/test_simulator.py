from concurrent.futures import ThreadPoolExecutor

import cocsim
import pytest
from cocsim.content import using
from cocsim.simulator import document


def test_example(simulator, scenario):
    r = simulator.run(scenario)
    assert (r.stars, r.percent, r.town_hall, r.ended_by) == (2, 83, True, "spent")


def test_same_battle_on_every_thread(simulator, scenario):
    with ThreadPoolExecutor(3) as pool:
        digests = list(pool.map(lambda _: simulator.run(scenario, digest=True).raw["digest"], range(3)))
    assert digests[0] and digests[0] == digests[1] == digests[2]


def test_replay_and_back(simulator, scenario):
    with using(simulator.version):
        replay = document(scenario)
    again = simulator.scenario(replay)
    assert simulator.run(again, digest=True).raw["digest"] == simulator.run(scenario, digest=True).raw["digest"]


def test_surrender_ends_the_battle(simulator, scenario):
    scenario["plan"]["surrender_ms"] = 10_000
    r = simulator.run(scenario)
    assert r.ended_by == "surrender" and r.seconds < 15


def test_unknown_name(simulator, scenario):
    scenario["army"]["units"][0]["unit"] = "Dragoon"
    with pytest.raises(ValueError, match="Dragoon is not in characters"):
        simulator.run(scenario)


def test_not_a_battle(simulator):
    with pytest.raises(ValueError, match="no base, army, plan"):
        simulator.run({})


def test_tables_not_fetched(tmp_path, monkeypatch):
    monkeypatch.setenv("COCSIM_HOME", str(tmp_path))
    with pytest.raises(cocsim.MissingTables, match="cocsim fetch"):
        cocsim.Simulator()
