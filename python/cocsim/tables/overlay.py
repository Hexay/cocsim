"""Every table's rows, keyed by entity id, then by offset. An offset is the column's place in the game's own record, or
one of the simulator's own for a value the record does not hold as such."""
from cocsim.tables import (
    abilities,
    buildings,
    guardians,
    projectiles,
    spells,
    split,
    targets,
    town_halls,
    traps,
    units,
    variants,
    weapons,
)
from cocsim.tables.fights import add_fights
from cocsim.tables.globals import globals_row


def _merged(*tables):
    out = {}
    for rows in tables:
        for gid, row in rows.items():
            out.setdefault(gid, {}).update(row)
    return out


def _text_keys(rows):
    return {str(k): _text_keys(v) if isinstance(v, dict) else v for k, v in rows.items()}


def build():
    """{"globals": {offset: value}, "data": {id: {offset: [value per level]}}, "bdata": {id: {offset: value}},
    "prefs" and "move_prefs": {id: [target id per level]}}, with text keys."""
    data = _merged(units.level_rows(), buildings.level_rows(), weapons.level_rows(), projectiles.level_rows(),
                   spells.level_rows(), traps.level_rows(), abilities.level_rows(), abilities.projectile_rows())
    add_fights(data)
    scalars = _merged(buildings.scalar_rows(), buildings.class_rows(), units.scalar_rows(), traps.scalar_rows(),
                      spells.scalar_rows(), split.scalar_rows(), town_halls.scalar_rows(), guardians.scalar_rows(),
                      variants.scalar_rows())
    return _text_keys({"globals": globals_row(), "data": data, "bdata": scalars, "prefs": targets.attack_targets(),
                       "move_prefs": targets.movement_targets()})
