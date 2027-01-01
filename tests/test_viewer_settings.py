"""Settings of a village's buildings, its defending troops, and where and what an attack can place."""
import itertools

import pytest
from cocsim import content
from cocsim.geometry import MAP, TILE, deployable
from cocsim.replay.build import to_doc
from cocsim.replay.layout import SUFFIXES
from cocsim.replay.split import base_of
from cocsim.rl.bases import convert, symmetric
from cocsim.viewer import armies, settings, village
from cocsim.viewer.attack import Attack, autopilot
from cocsim.viewer.game import Game
from cocsim.viewer.layout import described, layout
from cocsim.viewer.roster import roster, suggest


@pytest.fixture(scope="module", autouse=True)
def version(simulator):
    with content.using(simulator.version):
        yield


def test_the_ground_shown_red_is_what_the_game_refuses(simulator):
    base = village.starter(9)
    session = simulator.reset({"base": base, "army": armies.army(9, {"units": {"Barbarian": 2500}})})
    free, barbarian = deployable(base), content.ids("characters")["Barbarian"]
    for x, y in itertools.product(range(MAP), repeat=2):
        assert (session.deploy(barbarian, x * TILE, y * TILE) is None) == free[x, y]


def test_second_modes_in_the_games_own_fields_show():
    base = village.starter(13)
    bow = next(b for b in base["buildings"] if b["name"] == "X-Bow")
    trap = {"name": "Skeleton Trap", "level": 1, "x": 0, "y": 0}
    bow["client"], base["traps"] = {"attack_mode_war": True}, [{**trap, "client": {"air_mode": True}},
                                                                   {**trap, "x": 2, "alt_mode": True}]

    def others(**more):
        shown = layout({**base, **more})
        return [b["name"] for b in shown["buildings"] if b["other"]], [t["other"] for t in shown["traps"]]
    assert others() == ([], [True, True])
    assert others(client={"war_layout": 1}) == (["X-Bow"], [False, True])
    assert described("traps", "Skeleton Trap", 1)["modes"] and not described("traps", "Bomb", 1)["modes"]


def test_a_second_mode_can_be_switched_off_again():
    base = village.starter(13)
    bow = next(b for b in base["buildings"] if b["name"] == "X-Bow")
    bow.update(client={"attack_mode": True}, alt_mode=False)
    doc = to_doc(base, armies.army(13, {"units": {"Barbarian": 1}}), {"seed": 1})
    modes = {"attack_mode" + suffix for suffix in SUFFIXES}
    assert not any(b.get(k) for b in doc["level"]["buildings"] for k in modes)


def test_an_attack_places_one_siege_machine(simulator):
    army = armies.army(18, {"units": {"Barbarian": 1}, "sieges": {"Wall Wrecker": 1, "Battle Blimp": 1},
                            "castle": {"sieges": {"Stone Slammer": 1}}})
    attack = Attack.on_village(simulator, village.starter(18), army, 1)
    sieges = [i for i, k in enumerate(attack.kinds) if k.name in ("Wall Wrecker", "Battle Blimp", "Stone Slammer")]
    where = [round(v * TILE) for v in next(filter(None, attack.ring))]
    for first in sieges:
        twin = attack.fork()
        assert [twin.act(i, where) for i in (first, *sieges)] == [None, "army", "army", "army"]
        twin.session.step(1)
        twin.look()
        assert not any(twin.ready()[i] for i in sieges) and twin.ready()[1]
    game = Game(attack, autopilot, "sieges")
    game.advance(3000)
    assert sum(t["kind"] in sieges for t in game.taps) == 1


def test_a_squad_comes_out_one_by_one_at_the_owners_levels(simulator):
    army = armies.army(18, {"units": {"Wall Breaker Squad": 1}})
    game = Game(Attack.on_village(simulator, village.starter(18), army, 1), autopilot, "squad")
    game.advance(400)
    first = {}
    for frame in game.frames:
        for unit in frame["units"]:
            if unit[6] == 0:
                first.setdefault(unit[0], (frame["sub"], unit[7] + 1))
    subs, levels = zip(*sorted(first.values()))
    assert len(subs) == 5 and subs[1] - subs[0] >= 2400 // 16 - 8 and subs[4] > subs[1]
    assert set(levels) == {next(u["level"] for u in roster(18)["units"] if u["name"] == "Wall Breaker")}
    assert game.layout()["bursts"][content.ids("characters")["Wall Breaker"]] == 1.5


@pytest.mark.parametrize("town_hall", (9, 13, 19))
def test_a_village_keeps_its_settings_and_fights_with_them(simulator, town_hall):
    base = settings.opened(village.starter(town_hall))
    by_name = {b["name"]: b for b in base["buildings"]}
    by_name["Air Sweeper"]["aim"] = 90
    if town_hall >= 15:
        by_name["Spell Tower"]["weapon"] = "SpellTowerPoison"
    if town_hall >= 11:
        by_name["Crafting Station"]["crafted"] = {"name": "Cake Thrower", "modules": [2, 3, 4]}
    base["clan_castle"] = [{"unit": "Witch", "level": 1, "count": 2}]
    session = simulator.reset({"base": village.check(base), "army": armies.army(town_hall, suggest(roster(town_hall)))})
    again = settings.opened(base_of({**session.replay()}))
    kept = {b["name"]: {k: b[k] for k in settings.SETTINGS if k in b} for b in again["buildings"] if b["name"] in by_name
            and (b["x"], b["y"]) == (by_name[b["name"]]["x"], by_name[b["name"]]["y"])}
    for name in {"Air Sweeper", "Spell Tower", "Crafting Station"} & by_name.keys():
        assert kept[name] == {k: by_name[name][k] for k in settings.SETTINGS if k in by_name[name]}
    assert again["clan_castle"] == base["clan_castle"]
    aims = {b[0]: b[7] for b in session.observe(reveal_all=True)["buildings"]}
    assert 90 in aims.values()


def attacked(simulator, base, town_hall=18):
    game = Game(Attack.on_village(simulator, base, armies.army(town_hall, suggest(roster(town_hall))), 1), autopilot, "village")
    game.advance(20_000)
    return game


def test_defending_troops_come_out(simulator):
    base = {**village.starter(9), "clan_castle": [{"unit": "Wizard", "level": 3, "count": 4}]}
    wizard = content.ids("characters")["Wizard"]
    most = max(sum(u[1] == wizard and u[6] == 1 for u in f["units"]) for f in attacked(simulator, base, 9).frames)
    assert most == 4


def test_every_setting_changes_the_battle(simulator):
    base = village.starter(18)
    plain = attacked(simulator, base).frames
    for name, change in (("Air Sweeper", {"aim": 180}), ("Spell Tower", {"weapon": "SpellTowerPoison"}),
                         ("Crafting Station", {"crafted": {"name": "Cake Thrower", "modules": [10, 10, 10]}})):
        other = {**base, "buildings": [{**b, **change} if b["name"] == name else b for b in base["buildings"]]}
        assert attacked(simulator, village.check(other)).frames != plain, name


def test_a_crafting_station_looks_like_its_crafted_defense():
    station = {"name": "Crafting Station", "level": 1}
    looks = [settings.look({**station, "crafted": {"name": "Headhunter Tower", "modules": [level] * 3}}) for level in (1, 4, 10)]
    assert looks == ["Headhunter Tower-1", "Headhunter Tower-2", "Headhunter Tower-4"]
    assert settings.look(station) == "Crafting Station-1"


def test_settings_a_village_cannot_have():
    base = village.starter(9)
    castle = next(b for b in base["buildings"] if b["name"] == "Clan Castle")
    for more, why in (({"clan_castle": [{"unit": "Wizard", "level": 1, "count": 99}]}, "room for 30, not 396"),
                      ({"clan_castle": [{"spell": "Rage", "level": 1, "count": 1}]}, "no Rage can defend"),
                      ({"clan_castle": [{"unit": "Wizard", "level": 1, "count": 1}],
                        "buildings": [b for b in base["buildings"] if b is not castle]}, "need a Clan Castle"),
                      ({"buildings": [*base["buildings"][1:], {**base["buildings"][0], "aim": 90}]}, "can't point")):
        with pytest.raises(ValueError, match=why):
            village.check({**base, **more})
    for row, why in (({"name": "Spell Tower", "level": 1, "weapon": "SpellTowerPoison"}, "at level 1"),
                     ({"name": "Crafting Station", "level": 1,
                       "crafted": {"name": "Cake Thrower", "modules": [1, 1, 11]}}, "modules")):
        with pytest.raises(ValueError, match=why):
            settings.check(row)


def test_an_imported_village_keeps_its_settings():
    rows = [{"name": "Air Sweeper", "level": 1, "x": 5, "y": 5, "facing_deg": 0},
            {"name": "Spell Tower", "level": 2, "x": 9, "y": 9, "weapon": "SpellTowerPoison"},
            {"name": "Crafting Station", "level": 1, "x": 15, "y": 9, "crafted": "Cake Thrower"}]
    base = convert({"buildings": rows}, 17)
    assert [b.get("aim") for b in base["buildings"]] == [180, None, None]
    for row in base["buildings"]:
        settings.check(row)
    turned = [symmetric(base, k)["buildings"][0]["aim"] for k in (1, 2, 4, 5)]
    assert turned == [270, 0, 0, 90]
