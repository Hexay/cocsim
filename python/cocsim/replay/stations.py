"""Crafting Stations: the season's crafted defenses, their levels and the one in use, as lists of abilities."""
import struct

from cocsim import content
from cocsim.replay.layout import layout_index
from cocsim.tables.ability_bytes import row_bytes
from cocsim.tables.ability_ids import ability_pairs

STATION = 1_000_097
# addresses the simulator gives the abilities of stations, clear of everything it allocates itself
HEAD_BASE, HEAD_STEP = 0x64 << 48, 0x1000
ROW_BASE, ROW_STEP, LEVEL_STEP = 0x65 << 48, 0x10000, 0x800
HEAD_LEN, ID_AT = 0x40, 0x18


def _crafted(station, name):
    """[(ability, level index)] of a crafted defense: its own, at the level its modules add up to, then each module's."""
    defense = content.table("seasonal_defense_archetypes")[name][0]
    modules, module_ids = content.table("seasonal_defense_modules"), content.ids("seasonal_defense_modules")
    slots = {m["slot"]["id"]: m["slot"]["cnt"] for a in station["m_archetypes"] for m in a["m_modules"]}
    names = defense["Modules"].split(";")
    levels = [slots.get(module_ids[m], 0) for m in names]
    thresholds = [int(t) for t in str(defense["TotalModuleLevelThresholds"]).split(";")]
    return [(defense["SpecialAbility"], sum(sum(levels) >= t for t in thresholds)),
            *[(modules[m][0]["SpecialAbility"], lv) for m, lv in zip(names, levels)]]


def crafted_fields(name, levels, layout):
    """A Crafting Station's own keys with the crafted defense `name` in use, its three modules at `levels` (from 1)."""
    archetypes, ids = content.table("seasonal_defense_archetypes"), content.ids("seasonal_defense_modules")
    season = next((s for s, rows in content.table("seasonal_defense").items() if name in [r["Archetypes"] for r in rows]), None)
    if season is None:
        raise ValueError("%s is not a crafted defense" % name)
    modules = archetypes[name][0]["Modules"].split(";")
    if len(levels) != len(modules):
        raise ValueError("%s has %d modules" % (name, len(modules)))
    return {"m_pSeasonalDefenseData": content.ids("seasonal_defense")[season],
            "m_currentArchetype_%d" % layout: content.ids("special_abilities")[archetypes[name][0]["SpecialAbility"]],
            "m_archetypes": [{"m_modules": [{"slot": {"id": ids[m], "cnt": lv - 1}} for m, lv in zip(modules, levels)]}]}


def crafted_of(station):
    """{"name", "modules"} of the crafted defense a Crafting Station's own keys have in use, None without one."""
    in_use = next((v for k, v in station.items() if k.startswith("m_currentArchetype_")), None)
    current = content.names("special_abilities").get(in_use)
    names = [n for n, rows in content.table("seasonal_defense_archetypes").items() if rows[0]["SpecialAbility"] == current]
    if not names or "m_archetypes" not in station:
        return None
    return {"name": names[0], "modules": [level + 1 for _, level in _crafted(station, names[0])[1:]]}


class _Abilities:
    """Entries of the ability lists, and the data they point at."""

    def __init__(self):
        self.table, self.ids, self.data = content.table("special_abilities"), content.ids("special_abilities"), {}
        self.names, self.first = content.names("special_abilities"), min(self.ids.values())

    def entry(self, gid, level):
        index = gid - self.first
        head, row = HEAD_BASE + HEAD_STEP * index, ROW_BASE + ROW_STEP * index + LEVEL_STEP * level
        if head not in self.data:
            blank = bytearray(HEAD_LEN)
            struct.pack_into("<I", blank, ID_AT, gid)
            self.data[head] = bytes(blank)
        if row not in self.data:
            self.data[row] = row_bytes(self.table[self.names[gid]], level)
        return {"gid": gid, "level": level, "data": head, "row": row}

    def listed(self, name, level, in_use):
        levels = self.table[name]
        extras = ability_pairs(levels[min(level, len(levels) - 1)], "ExtraAbilities", "ExtraAbilityLevels", self.ids)
        return {**self.entry(self.ids[name], level), "game": in_use,
                "extras": [self.entry(*e) for e in extras] if in_use else []}


def stations(doc):
    """{"stations": [{"gid", "abilities"}], "defs": {address: bytes as hex}}, None without a station."""
    level, out, abilities = doc["level"], [], _Abilities()
    seasons, season_names = content.table("seasonal_defense"), content.names("seasonal_defense")
    archetypes = content.table("seasonal_defense_archetypes")
    for b in level.get("buildings") or []:
        if b.get("data") != STATION:
            continue
        season = season_names.get(b.get("m_pSeasonalDefenseData"))
        current, listed = b.get("m_currentArchetype_%d" % layout_index(level)), []
        for row in seasons[season] if season and "m_archetypes" in b else []:
            in_use = abilities.ids[archetypes[row["Archetypes"]][0]["SpecialAbility"]] == current
            listed += [abilities.listed(name, lv, in_use) for name, lv in _crafted(b, row["Archetypes"])]
        out.append({"gid": b["id"], "abilities": listed})
    return {"stations": out, "defs": {str(a): d.hex() for a, d in abilities.data.items()}} if out else None
