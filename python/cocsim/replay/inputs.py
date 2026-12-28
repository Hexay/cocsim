"""The native module's input from a replay document (src/api.rs `Tables::run`)."""
from cocsim.replay import commands as cmd
from cocsim.replay.army import army
from cocsim.replay.hero_flags import hero_flags
from cocsim.replay.hero_gear import hero_gear
from cocsim.replay.hero_kit import hero_kits
from cocsim.replay.stations import stations
from cocsim.replay.weapon_modes import weapon_modes


def _commands(doc):
    placed, reveals = cmd.deploys(doc), cmd.reveals(doc)
    return {"abilities": cmd.abilities(doc), "places": placed + cmd.redeploys(doc), "log": cmd.battle_log(doc, placed),
            "cc": cmd.defending_castle(doc), "payload": cmd.attacking_castle(doc), "troops": cmd.own_levels(doc),
            "reveal": [r[0] for r in reveals], "reveal_objs": reveals, "kits": hero_kits(doc), "squads": cmd.squads(doc),
            "army": army(doc), "surrender": cmd.surrender(doc)}


def _document(doc, revealed):
    """Without a reveal command the castle fills from the defender's own units, whose levels then need the same
    correction as the command's."""
    units = doc["defender"].get("alliance_units")
    if revealed or not units:
        return doc
    fixed = [{**u, "lvl": cmd.slot_level(u["id"], u["lvl"])} for u in units]
    return {**doc, "defender": {**doc["defender"], "alliance_units": fixed}}


def native_input(doc):
    commands = _commands(doc)
    return {"doc": _document(doc, commands["reveal"]), "commands": commands, "flags": hero_flags(doc),
            "gear": hero_gear(doc), "weapons": weapon_modes(doc), "stations": stations(doc)}
