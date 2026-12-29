"""The viewer's villages, armies and battles, at any Town Hall."""
import json

import pytest
from cocsim import content
from cocsim.viewer import armies, villages
from cocsim.viewer.attack import Attack, autopilot, before
from cocsim.viewer.game import Game
from cocsim.viewer.roster import roster, suggest

SOURCE = {"buildings": [{"name": "Town Hall", "level": 18, "x": 20, "y": 20}, {"name": "Cannon", "level": 5, "x": 28, "y": 20}],
          "traps": [{"name": "Bomb", "level": 2, "x": 15, "y": 15}],
          "heroes": [{"hero": "Smasher", "level": 3, "x": 20, "y": 20, "size": 4}]}


@pytest.fixture(scope="module", autouse=True)
def version(simulator):
    with content.using(simulator.version):
        yield


def small(town_hall):
    """A village with a Town Hall and a cannon."""
    source = json.loads(json.dumps(SOURCE)) | {"heroes": []}
    source["buildings"][0]["level"] = town_hall
    return villages.village(source, town_hall)


@pytest.mark.parametrize("town_hall", range(1, 20))
def test_a_suggested_army_fits_and_fights(simulator, town_hall):
    has = roster(town_hall)
    choice = suggest(has)
    space = {u["name"]: u["space"] for u in has["units"]}
    assert 0 < sum(space[n] * c for n, c in choice["units"].items()) <= has["space"]["units"]
    game = Game(Attack.on_village(simulator, small(town_hall), armies.army(town_hall, choice), 1), autopilot, "small")
    game.advance(20_000)
    assert game.over and game.frames[-1]["percent"] > 0 and sum(game.frames[-1]["left"]) < sum(game.frames[0]["left"])


def test_what_a_town_hall_has():
    names = {t: {u["name"] for u in roster(t)["units"]} for t in (1, 9, 12)}
    assert "Barbarian" in names[1] and "Dragon" not in names[1]
    assert "Dragon" in names[9] and "Super Archer" not in names[9] and "Super Archer" in names[12]
    assert not roster(13)["pets"] and roster(14)["pets"]
    with pytest.raises(ValueError, match="no Dragon"):
        armies.army(1, {"units": {"Dragon": 1}})


def test_a_guardian_moves_into_its_town_hall(simulator):
    base = villages.village(SOURCE, 18)
    assert not base.get("heroes")
    army = armies.army(18, {"units": {"Giant": 20}})
    attack = Attack.on_village(simulator, base, army, 1)
    game = Game(attack, autopilot, "guarded")
    game.advance(6000)
    smasher = content.ids("characters")["Smasher"]
    assert any(u[1] == smasher and u[6] == 1 for f in game.frames for u in f["units"])


def test_a_recorded_battle_can_be_taken_over(simulator):
    played = Game(Attack.on_village(simulator, small(5), armies.army(5, {"units": {"Barbarian": 20}}), 1), autopilot, "small")
    played.advance(20_000)
    doc = json.loads(played.replay())
    recorded = Game(Attack.recorded(simulator, doc), None, "recorded")
    recorded.advance(20_000)
    assert [recorded.frames[-1][k] for k in ("stars", "percent")] == [played.frames[-1][k] for k in ("stars", "percent")]
    assert [t["kind"] for t in recorded.taps] == [t["kind"] for t in played.taps]
    middle = played.taps[10]["sub"]
    cut = before(doc, middle)
    assert len(cut["cmd"]) == len(doc["cmd"]) - 10
    attack = Attack.recorded(simulator, cut)
    attack.follow(middle + 8)
    attack.look()
    assert sum(attack.left()) == 10


def test_copies_of_a_battle_are_imported_once(simulator, tmp_path):
    game = Game(Attack.on_village(simulator, small(3), armies.army(3, {"units": {"Barbarian": 5}}), 1), autopilot, "small")
    game.advance(500)
    doc = json.loads(game.replay())
    doc["attacker"]["name"] = "someone"
    for path, battle in (("new/a.json", doc), ("old/a.json", doc), ("other/a.json", {**doc, "cmd": doc["cmd"][:2]})):
        (tmp_path / path).parent.mkdir()
        (tmp_path / path).write_text(json.dumps(battle))
    found = villages.collect_replays(tmp_path)
    assert [r["name"] for r in found] == ["a", "a-2"] and "someone" not in json.dumps(found)


def test_villages_are_imported(tmp_path):
    folder = tmp_path / "th18" / "source__name@hash"
    folder.mkdir(parents=True)
    (folder / "base.json").write_text(json.dumps(SOURCE))
    (tmp_path / "other.json").write_text("{}")
    found = villages.collect_villages(tmp_path)
    assert list(found) == [18] and found[18][0]["name"] == "name"
    assert villages.collect_replays(tmp_path) == []
