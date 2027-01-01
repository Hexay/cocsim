"""A replay document from a scenario: base + army + plan (docs/scenarios.md)."""
from cocsim import content
from cocsim.replay.commands import (
    CAST_SPELL,
    DEPLOY,
    HERO_ABILITY,
    HERO_DEPLOY,
    PLACE_PORTAL,
    RECALL,
    REVEAL,
    SURRENDER,
    UNIT_ABILITY,
    tick,
)
from cocsim.replay.layout import MODE, SUFFIXES, active_layout, layout_index
from cocsim.replay.stations import crafted_fields
from cocsim.tables.common import gids

SUB_MS = 16
FIRST_SUB = 100     # the sub-step of a plan's t_ms 0
LAST = 1 << 30     # "order" of a row without one
WAR, REGULAR = 5, 1     # level "matchType"; REGULAR: an unranked multiplayer battle
GOLD = 3_000_001
AUTO_ABILITIES = 35     # index in the attacker's "variables"
IDS = {"buildings": 500_000_000, "traps": 504_000_000, "heroes": 510_000_000}
START = 7070
# plan list -> (command type, name key, name table); cc troops and spells carry "cc": true
KINDS = {"deploys": (DEPLOY, "unit", "characters"), "heroes": (HERO_DEPLOY, "hero", "heroes"),
         "spells": (CAST_SPELL, "spell", "spells"), "portals": (PLACE_PORTAL, "building", "buildings"),
         "abilities": (HERO_ABILITY, "hero", "heroes"), "unit_abilities": (UNIT_ABILITY, "unit", "characters"),
         "recalls": (RECALL, None, None)}
PLACED = {DEPLOY, HERO_DEPLOY, CAST_SPELL, PLACE_PORTAL, RECALL}
# a building's own keys, passed through when set
CLIENT = ("attack_mode", "aim_angle", "air_mode", "m_archetypes", "m_pSeasonalDefenseData", "m_currentArchetype_",
          "m_currentGuardians_")
UPGRADING = ("const_t", "m_pUpgradeTimerRemainingSeconds")
CLIENT_ONE = ("ammo", "gear", "locked", "wp_lvl", "mode", "air_mode", "minilvl", "building_variant") + UPGRADING
# the level's own keys, passed through in base["client"]: the guardians' levels and the layout that picks one
CLIENT_LEVEL = ("guardian_manager", "war_layout", "war_base", "active_layout")
FLAGS = ("m_consumableMaxOutEquipment", "m_consumableMaxOutTroops", "m_consumableMaxOutHeroes", "m_consumableMaxOutSpells",
         "m_consumableMaxOutPets", "booster_max_out_army", "booster_hp")


def _gid(table, name):
    """GlobalID of a name; a GlobalID passes through."""
    if isinstance(name, int):
        return name
    if name not in content.ids(table):
        raise ValueError("%s is not in %s" % (name, table))
    return content.ids(table)[name]


def _name(table, gid):
    """The name, or the GlobalID itself when the name does not lead back to it."""
    name = content.names(table).get(gid)
    return name if name is not None and content.ids(table)[name] == gid else gid


def _unit_table(gid):
    return "spells" if gid // 1_000_000 == 26 else "characters"


def _rows(levels):
    return [{"id": g, "cnt": lv - 1} for g, lv in levels]


def _counts(rows, table, key):
    return [{"id": _gid(table, r[key]), "cnt": r["count"]} for r in rows or []]


def _castle(rows):
    return [{"id": _gid("spells", r["spell"]) if "spell" in r else _gid("characters", r["unit"]), "cnt": r["count"],
             "lvl": r["level"] - 1} for r in rows or []]


def _castle_rows(units):
    return [{"spell" if _unit_table(u["id"]) == "spells" else "unit": _name(_unit_table(u["id"]), u["id"]),
             "level": u["lvl"] + 1, "count": u["cnt"]} for u in units or []]


def _placed(rows, table):
    out, logic = [], content.table(table)
    for i, r in enumerate(rows or []):
        o = {"data": _gid(table, r["name"]), "id": r.get("id", IDS[table] + i), "lvl": r["level"] - 1, "x": r["x"], "y": r["y"]}
        o.update(r.get("client") or {})
        if "alt_mode" in r:
            o.update({MODE[table] + suffix: bool(r["alt_mode"]) for suffix in SUFFIXES})
        if "aim" in r:
            o.update(aim_angle=r["aim"], aim_angle_war=r["aim"])
        if "weapon" in r:
            o.update(dict.fromkeys(("attack_mode_weapon", "attack_mode_war_weapon"), gids("weapons")[r["weapon"]]))
        ammo = logic[r["name"]][0].get("AmmoCount") if isinstance(r["name"], str) else None
        if ammo and "ammo" not in o:
            o["ammo"] = ammo
        out.append(o)
    return out


def _level(base):
    """(level JSON, the reveal command's hidden buildings and traps; None in a regular battle, whose level lists them all)."""
    logic = content.table("buildings")
    hidden = {g for g, n in content.names("buildings").items() if logic[n][0].get("Hidden") is True}
    blds = _placed(base["buildings"], "buildings")
    rows = base.get("traps") or []
    traps = _placed(rows, "traps")
    shown = {t["id"] for t, r in zip(traps, rows) if r.get("visible")}
    hero_key = "m_defendingHero_%d" % active_layout(base.get("client") or {})
    flags = [{"data": h.get("flag", 94_000_000), "id": h.get("id", IDS["heroes"] + i),
              hero_key: _gid("heroes", h["hero"]), "x": h["x"], "y": h["y"]}
             for i, h in enumerate(base.get("heroes") or [])]
    kind = base.get("match_type", WAR)
    level = {"war": kind != REGULAR, "matchType": kind, "heroFlags": flags, **(base.get("client") or {})}
    for o, r in zip(blds, base["buildings"]):
        if "crafted" in r:
            o.update(crafted_fields(r["crafted"]["name"], r["crafted"]["modules"], layout_index(level)))
    if kind == REGULAR:
        return {**level, "buildings": blds, "traps": traps}, None
    level.update(buildings=[b for b in blds if b["data"] not in hidden], traps=[t for t in traps if t["id"] in shown])
    return level, {"bu": [b for b in blds if b["data"] in hidden], "tr": [t for t in traps if t["id"] not in shown]}


def _defender(base):
    heroes = [(_gid("heroes", h["hero"]), h) for h in base.get("heroes") or []]
    th = base.get("town_hall") or next(b["level"] for b in base["buildings"] if b["name"] == "Town Hall")
    return {"town_hall_lvl": th - 1, "hero_upgrade": _rows((g, h["level"]) for g, h in heroes),
            "hero_states": [{"id": g, "cnt": h.get("state", 3)} for g, h in heroes],
            "hero_modes": [{"id": g, "cnt": h["mode"]} for g, h in heroes if "mode" in h],
            # a Town Hall variant needs a troop level of its owner's
            "unit_upgrades": _rows((_gid("characters", n), lv) for n, lv in (base.get("troop_levels") or {}).items()),
            "alliance_units": _castle(base.get("clan_castle"))}


def _attacker(army):
    heroes = [(_gid("heroes", h["hero"]), h) for h in army.get("heroes") or []]
    logic = content.table("characters")
    sieges = {g for g, n in content.names("characters").items() if logic[n][0].get("ProductionBuilding") == "Siege Workshop"}
    chars = [(_gid("characters", n), lv) for n, lv in (army.get("troop_levels") or {}).items()]
    items = [(i, g) for g, h in heroes for i in h.get("equipment") or []]
    castle = army.get("clan_castle") or {}
    return {"town_hall_lvl": army["town_hall"] - 1, "units": _counts(army.get("units"), "characters", "unit"),
            "spells": _counts(army.get("spells"), "spells", "spell"), "sieges": _counts(army.get("sieges"), "characters", "unit"),
            "unit_upgrades": _rows(c for c in chars if c[0] not in sieges),
            "sieges_upgrades": _rows(c for c in chars if c[0] in sieges),
            "spell_upgrades": _rows((_gid("spells", n), lv) for n, lv in (army.get("spell_levels") or {}).items()),
            "hero_upgrade": _rows((g, h["level"]) for g, h in heroes),
            "hero_states": [{"id": g, "cnt": 3} for g, _ in heroes], "home_village_hero_line_up": [g for g, _ in heroes],
            "hero_modes": [{"id": g, "cnt": h["mode"]} for g, h in heroes if "mode" in h],
            "pets": [x for g, h in heroes if h.get("pet") for x in (g, _gid("pets", h["pet"]["name"]))],
            "pet_upgrades": _rows((_gid("pets", h["pet"]["name"]), h["pet"]["level"]) for _, h in heroes if h.get("pet")),
            "character_item_equipped_characters": [{"f": _gid("character_items", i["name"]), "s": g} for i, g in items],
            "character_item_upgrades": _rows((_gid("character_items", i["name"]), i["level"]) for i, _ in items),
            "alliance_units": _castle(castle.get("units")), "castle_total": castle.get("capacity", 0),
            "variables": [0] * AUTO_ABILITIES + [int(army.get("auto_abilities", True))],
            "resources": [{"id": GOLD, "cnt": army.get("gold", 0)}], **{f: True for f in army.get("boosts") or []}}


def _commands(plan, hidden, castle):
    """The command list: battle start and the reveal (`hidden`; None: neither), then the plan's, as the client queues
    them (by sub-step, then by the rows' "order")."""
    first = plan.get("first_sub", FIRST_SUB)
    cmds = []
    for kind, (ct, key, table) in KINDS.items():
        for r in plan.get(kind) or []:
            c = {"base": {"t": first + r["t_ms"] // SUB_MS}}
            if key:
                c["d"] = _gid(table, r[key])
            if ct in PLACED:
                c["x"], c["y"] = (round(r[k] * 512 / 1000) for k in ("x", "y"))
            if ct == DEPLOY:
                c["a"] = bool(r.get("cc"))
            if ct == CAST_SPELL and r.get("cc"):
                c["dl"] = next(u["lvl"] for u in castle if u["id"] == c["d"])
            if ct == UNIT_ABILITY:
                c["t"] = c.pop("base")["t"]
            if ct == RECALL:
                c.update(i=r.get("index", 0), a=bool(r.get("side")))
            cmds.append((r.get("order", LAST), {"ct": ct, "c": c}))
    if plan.get("surrender_ms") is not None:
        cmds.append((LAST, {"ct": SURRENDER, "c": {"t": first + plan["surrender_ms"] // SUB_MS}}))
    cmds = [c for _, c in sorted(cmds, key=lambda r: (tick(r[1]), r[0]))]
    if hidden is None:
        return cmds
    reveal = plan.get("reveal_sub", min(80, first - 1))
    return [{"ct": START, "c": {"t": 0}}, {"ct": REVEAL, "c": {"t": reveal, **hidden}}] + cmds


def to_doc(base, army, plan):
    """What the game would have stored for this battle, without its result."""
    level, hidden = _level(base)
    defender, attacker = _defender(base), base.get("attacker") or _attacker(army)
    if hidden is not None and defender["alliance_units"]:
        hidden["au"] = defender["alliance_units"]
    return {"level": level, "attacker": attacker, "defender": defender, "timestamp": plan["seed"],
            "cmd": _commands(plan, hidden, attacker["alliance_units"])}
