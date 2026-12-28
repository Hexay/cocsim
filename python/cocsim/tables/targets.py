"""Whom a unit prefers to attack and to walk to: the id of a building or a building class, 0 without one."""
from cocsim.tables.common import UNIT_TABLES, entities, gids


def _with_any(rows):
    return {gid: ids for gid, ids in rows if any(ids)}


def attack_targets():
    """{unit id: [id per level]} of the units with a preference; a building goes before a class."""
    buildings, classes = gids("buildings"), gids("building_classes")
    return _with_any((gid, [buildings.get(lv.get("PreferedTargetBuilding"))
                            or classes.get(lv.get("PreferedTargetBuildingClass"), 0) for lv in levels])
                     for name in UNIT_TABLES for gid, levels in entities(name))


def movement_targets():
    """{character id: [id per level]} of the characters with a PreferredMovementTarget; a class goes before a building."""
    either = {**gids("buildings"), **gids("building_classes")}
    return _with_any((gid, [either.get(lv.get("PreferredMovementTarget"), 0) for lv in levels])
                     for gid, levels in entities("characters"))
