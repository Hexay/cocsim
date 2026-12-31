"""Changing battles, building villages, and whole armies with their links."""
import json

import pytest
from cocsim import content
from cocsim.viewer import armies, army_link, saved, village
from cocsim.viewer.attack import Attack, autopilot
from cocsim.viewer.game import Game
from cocsim.viewer.roster import roster, suggest
from cocsim.viewer.service import Games

LINK = army_link.START + "h0p4e51_14-1p3e39_48i2x5-1x135d1x2u2x17-8x10s3x11"


@pytest.fixture(scope="module", autouse=True)
def version(simulator):
    with content.using(simulator.version):
        yield


@pytest.fixture
def games(monkeypatch, tmp_path, simulator):
    monkeypatch.setattr(saved, "folder", lambda: tmp_path)
    return Games()


def played(simulator, town_hall=5, count=20):
    army = armies.army(town_hall, {"units": {"Barbarian": count}})
    game = Game(Attack.on_village(simulator, village.starter(town_hall), army, 1), autopilot, "small")
    game.advance(20_000)
    return game


def plain(taps):
    return [{k: t[k] for k in ("sub", "kind", "where")} for t in taps]


def test_the_same_taps_give_the_same_battle(simulator):
    game = played(simulator)
    twin = game.changed(plain(game.taps))
    twin.advance(20_000)
    assert twin.frames == game.frames and plain(twin.taps) == plain(game.taps)


def test_changed_taps_play_as_a_new_battle_would(simulator):
    game = played(simulator)
    taps = plain(game.taps)
    late = {**taps[12], "sub": taps[12]["sub"] + 200}
    twin = game.changed(taps[:12] + [late] + taps[14:])
    assert twin.frames[-1]["sub"] <= taps[12]["sub"] and len(twin.taps) == len(taps) - 1
    twin.advance(20_000)
    assert twin.over and not any(t["refused"] for t in twin.taps)
    assert simulator.run(json.loads(twin.replay())).percent == twin.frames[-1]["percent"]
    assert len(game.taps) == len(taps) and game.frames[-1]["over"]


def test_a_tap_the_game_refuses_says_why(simulator):
    game = played(simulator)
    taps = plain(game.taps)
    hall = game.attack.base["buildings"][0]
    twin = game.changed([{**taps[0], "where": [hall["x"] * 512, hall["y"] * 512]}, *taps[1:]])
    twin.advance(20_000)
    assert [t["refused"] for t in twin.taps][:2] == ["tile", None]


def test_edits_are_checked(games):
    start = games.start({"type": "starter", "townHall": 3}, 3, {"units": {"Barbarian": 5}}, "auto", 1)
    edited = games.edit(start["id"], [{"sub": 200, "kind": 1, "where": [512, 512]}])
    assert edited["id"] != start["id"] and len(edited["taps"]) == 1
    with pytest.raises(ValueError, match="needs a place"):
        games.edit(start["id"], [{"sub": 200, "kind": 1, "where": None}])
    with pytest.raises(ValueError, match="no such action"):
        games.edit(start["id"], [{"sub": 200, "kind": 9, "where": [0, 0]}])


@pytest.mark.parametrize("town_hall", range(1, 20))
def test_a_starting_village_is_whole_and_can_be_attacked(simulator, town_hall):
    base = village.check(village.starter(town_hall))
    placed = [r.get("name") or r["hero"] for t in village.TABLES for r in base[t]]
    wanted = {t["name"]: t["count"] for t in village.things(town_hall)
              if t["count"] and t["name"] not in village.EVENT}
    assert {n: placed.count(n) for n in wanted if n != "Wall"} == {n: c for n, c in wanted.items() if n != "Wall"}
    army = armies.army(town_hall, suggest(roster(town_hall)))
    game = Game(Attack.on_village(simulator, base, army, 1), autopilot, "starter")
    game.advance(2500)
    assert game.frames[-1]["units"]


def test_a_village_that_cannot_stand():
    base = village.empty(9)
    cannon = {"name": "Cannon", "level": 1, "x": 24, "y": 24}
    for more, why in ((cannon, "Cannon stands on Town Hall"), ({**cannon, "x": 48}, "off the map"),
                      ({**cannon, "level": 99}, "no level"), ({**cannon, "name": "Canon"}, "no Canon"),
                      ({"name": "Town Hall", "level": 9, "x": 5, "y": 5}, "one Town Hall")):
        with pytest.raises(ValueError, match=why):
            village.check({**base, "buildings": [*base["buildings"], more]})


def test_merged_buildings_use_up_their_parts():
    counts = {t["name"]: t["count"] for t in village.things(16)}
    assert (counts["Ricochet Cannon"], counts["Cannon"]) == (2, 3)


def test_an_army_link_goes_both_ways():
    choice = army_link.read(LINK)
    assert choice["heroes"][0] == {"name": "Barbarian King", "pet": "Phoenix", "equipment": ["Stick Horse", "Spiky Ball"]}
    assert choice["castle"]["sieges"] and choice["castle"]["units"] and choice["castle"]["spells"] and choice["spells"]
    assert army_link.read(army_link.write(choice)) == choice
    for bad in ("https://example.com/?army=u1x1", army_link.START, army_link.START + "u1x1;drop", army_link.START + "u1x99999"):
        with pytest.raises(ValueError):
            army_link.read(bad)


def test_a_hero_takes_its_equipment_and_pet_and_a_siege_machine_the_castle(simulator):
    hero = {"name": "Barbarian King", "equipment": ["Giant Gauntlet", "Spiky Ball"], "pet": "Phoenix"}
    choice = {"units": {"Barbarian": 1}, "sieges": {"Wall Wrecker": 1}, "heroes": [hero], "castle": {"units": {"Giant": 3}}}
    army = armies.army(18, choice)
    assert armies.choice_of(army)["heroes"] == [hero] and armies.choice_of(army)["castle"]["units"] == {"Giant": 3}
    game = Game(Attack.on_village(simulator, village.starter(18), army, 1), autopilot, "whole")
    game.advance(20_000)
    seen = {u[1] for f in game.frames for u in f["units"]}
    assert {content.ids("characters")["Giant"], content.ids("pets")["Phoenix"]} <= seen
    for wrong, why in (({"heroes": [{**hero, "equipment": ["Magic Mirror"]}]}, "can't wear"), ({"sieges": {}}, "need a siege"),
                       ({"heroes": [hero, {"name": "Archer Queen", "pet": "Phoenix"}]}, "one hero only")):
        with pytest.raises(ValueError, match=why):
            armies.army(18, {**choice, **wrong})


def test_own_villages_and_armies_are_kept(games, tmp_path):
    games.save("villages", "Mine", village.starter(4))
    menu = games.save("armies", "Barbs", {"attacker": 4, "choice": {"units": {"Barbarian": 9}}})
    assert menu["ownVillages"] == [{"name": "Mine", "townHall": 4}] and menu["ownArmies"][0]["name"] == "Barbs"
    assert games.shelves.village({"type": "own", "name": "Mine"})["base"]["town_hall"] == 4
    assert games.delete("villages", "Mine")["ownVillages"] == []
    for name in ("../x", "", "a/b"):
        with pytest.raises(ValueError):
            saved.save("villages", name, {})
    with pytest.raises(ValueError):
        games.save("villages", "Bad", {**village.empty(4), "buildings": []})


def test_recalled_troops_come_back_by_their_card(simulator):
    army = armies.army(13, {"units": {"Dragon": 3}, "spells": {"Recall": 1}})
    game = Game(Attack.on_village(simulator, village.starter(13), army, 1), None, "recall")
    dragon, spell, card = ([k.method for k in game.attack.kinds].index(m) for m in ("deploy", "spell", "redeploy"))
    x, y = (round(v * 512) for v in next(filter(None, game.attack.ring)))
    assert [game.tap(dragon, x, y) for _ in range(3)] == [None] * 3 and game.tap(card, x, y) == "army"
    game.advance(game.attack.session.sub + 80)
    first = next(u for u in game.frames[-1]["units"] if u[6] == 0)
    assert game.tap(spell, first[2], first[3]) is None
    game.advance(game.attack.session.sub + 160)
    frame = game.frames[-1]
    away = {u[0] for u in frame["away"]}
    assert len(away) == frame["left"][card] == 3 and not away & {u[0] for u in frame["units"]}
    assert frame["recalled"] == "characters/Dragon"
    assert game.tap(card, x, y) is None
    game.advance(game.attack.session.sub + 40)
    frame = game.frames[-1]
    assert away <= {u[0] for u in frame["units"]} and not frame["away"] and not frame["left"][card]
    twin = game.changed(plain(game.taps))
    twin.advance(game.attack.session.sub)
    assert twin.frames[-1] == frame


def test_the_autopilot_places_recalled_troops_again(simulator):
    army = armies.army(13, {"units": {"Dragon": 6}, "spells": {"Recall": 1}})
    game = Game(Attack.on_village(simulator, village.starter(13), army, 1), autopilot, "recall")
    game.advance(20_000)
    assert "redeploy" in {game.attack.kinds[t["kind"]].method for t in game.taps} and not game.frames[-1]["away"]
