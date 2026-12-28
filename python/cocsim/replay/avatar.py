"""The attacker's levels, equipment and pets as a battle uses them. A replay document counts levels from 0; `cnt` + 1 is
the level the game shows."""
from cocsim import content

HERO_MODE_CMD = 7216
# boosts that raise a table's levels to the most the attacker's Town Hall allows
MAX_OUT = {"characters": ("m_consumableMaxOutTroops", "booster_max_out_army"),
           "spells": ("m_consumableMaxOutSpells", "booster_max_out_army"),
           "pets": ("m_consumableMaxOutPets", "booster_hp")}


def _levels(rows):
    return {r["id"]: r["cnt"] + 1 for r in rows or []}


def _town_hall(avatar):
    return (avatar.get("town_hall_lvl") or 0) + 1


def _building_level(name, town_hall):
    """The highest level of a building at `town_hall`."""
    return sum(1 for lv in content.table("buildings")[name] if lv["TownHallLevel"] <= town_hall)


def _top_levels(table, building, column, town_hall):
    """{entity: the highest level `building` allows at `town_hall`}."""
    top = _building_level(building, town_hall)
    return {n: sum(1 for lv in levels if (lv.get(column) or 0) <= top) for n, levels in content.table(table).items()}


def _raised(own, table, tops):
    ids = content.ids(table)
    return {**own, **{ids[n]: max(own.get(ids[n], 1), lv) for n, lv in tops.items() if n in ids}}


def _allowed(item):
    return [h for h in str(item[0].get("AllowedCharacters") or "").split(";") if h]


def hero_kit(doc):
    """{hero: {"equipment": [[item, level]], "pet": [pet, level] or absent}} of the attacker."""
    a, th = doc["attacker"], _town_hall(doc["attacker"])
    heroes, items, pets = (content.names(t) for t in ("heroes", "character_items", "pets"))
    item_levels, pet_levels = _levels(a.get("character_item_upgrades")), _levels(a.get("pet_upgrades"))
    if a.get("m_consumableMaxOutEquipment"):
        item_levels = _raised(item_levels, "character_items",
                              _top_levels("character_items", "Blacksmith", "RequiredBlacksmithLevel", th))
    if any(a.get(k) for k in MAX_OUT["pets"]):
        pet_levels = _raised(pet_levels, "pets", _top_levels("pets", "Pet House", "LaboratoryLevel", th))
    kit: dict = {}
    for worn in a.get("character_item_equipped_characters") or []:
        hero, item = heroes.get(worn["s"]), items.get(worn["f"])
        levels = content.table("character_items").get(item)
        if levels and hero in _allowed(levels):
            kit.setdefault(hero, {"equipment": []})["equipment"].append([item, min(item_levels.get(worn["f"], 1), len(levels))])
    pairs = a.get("pets") or []
    for hero_id, pet_id in zip(pairs[::2], pairs[1::2]):
        hero, pet = heroes.get(hero_id), pets.get(pet_id)
        if pet_id and pet:
            top = len(content.table("pets")[pet])
            kit.setdefault(hero, {"equipment": []})["pet"] = [pet, min(pet_levels.get(pet_id, 1), top)]
    return kit


def alt_heroes(doc):
    """The attacking heroes in their other mode (a Grand Warden in the air)."""
    heroes, modes = content.names("heroes"), {m["id"]: m.get("cnt") for m in doc["attacker"].get("hero_modes") or []}
    modes.update(mode_commands(doc.get("cmd") or []))
    return {heroes[h] for h, m in modes.items() if m and h in heroes}


def mode_commands(cmds):
    """{hero id: mode} of each hero's last mode command before its deploy; a placed hero's mode is fixed."""
    deployed, modes = set(), {}
    for c in cmds:
        body = c.get("c") or {}
        if c.get("ct") == HERO_MODE_CMD and body.get("h") not in deployed and body.get("m") in (0, 1):
            modes[body["h"]] = body["m"]
        elif "d" in body:
            deployed.add(body["d"])
    return modes


def boosted_levels(doc, table):
    """{name: level} of the attacker's troops ("characters") or "spells", with a Max Out boost."""
    a, names = doc["attacker"], content.names(table)
    rows = a.get("unit_upgrades" if table == "characters" else "spell_upgrades")
    own = {names[g]: lv for g, lv in _levels(rows).items() if g in names}
    if not any(a.get(k) for k in MAX_OUT[table]):
        return own
    top = _top_levels(table, "Laboratory", "LaboratoryLevel", _town_hall(a))
    return {n: max(own.get(n, 1), lv) for n, lv in top.items() if lv}


def troop_levels(doc):
    """{troop: level}, a super troop's from its original's: the row whose VisualLevel is the original's level."""
    levels, chars = dict(boosted_levels(doc, "characters")), content.table("characters")
    for (licence, *_) in content.table("super_licences").values():
        original, sup = licence["Original"], licence["Replacement"]
        if original in levels and sup in chars:
            rows = enumerate(chars[sup], 1)
            levels[sup] = next((i for i, r in rows if r.get("VisualLevel") == levels[original]), levels.get(sup, 1))
    return levels


def lab_levels(avatar):
    """{troop: level} of the avatar's own Laboratory and Workshop, without boosts."""
    names = content.names("characters")
    return {names[u["id"]]: u["cnt"] + 1 for k in ("unit_upgrades", "sieges_upgrades")
            for u in avatar.get(k) or [] if u["id"] in names}
