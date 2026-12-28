"""Supercharges: the mini levels past a building's last level, on the row of the building that names them in MiniLevels."""
from cocsim.content import table
from cocsim.tables.common import num, spread

# the simulator's own offsets for the per-mini-level columns start here
MINI = 0x12000
COLUMNS = {0xD0: "Hitpoints", 0xD8: "DPS", 0xE0: "DPSLv2", 0xE8: "DPSLv3", 0xF8: "ProjectileSpellDamageBoost"}
ALT_DPS = 0xF0
BUFF_COUNT, BUFFS = 0x12100, 0x12110    # + i: levels added to the building's special ability i
LEVEL_COUNT, MINI_COUNT = 0xF8, 0x5A8


def _carried(values):
    """A 0 keeps the previous level's value."""
    out = []
    for v in values:
        out.append(v or (out[-1] if out else 0))
    return out


def _buffs(lv):
    cell = lv.get("SpecialAbilityLevelBuff")
    return [int(v) for v in str(cell).split(";")] if cell not in (None, "") else []


def _mini_levels(levels):
    name = levels[0].get("MiniLevels")
    return table("mini_levels")[name] if name else []


def level_columns(levels):
    """{offset: [value per mini level]}, {} for a building without them."""
    mini = _mini_levels(levels)
    if not mini:
        return {}
    buffs = [_buffs(lv) for lv in mini]
    return {**{MINI + off: _carried([num(lv.get(col)) for lv in mini]) for off, col in COLUMNS.items()},
            MINI + ALT_DPS: _carried([num(lv.get("AltDPS")) or num(lv.get("DPS")) for lv in mini]),
            BUFF_COUNT: [len(b) for b in buffs], **spread(BUFFS, buffs)}


def scalar_columns(levels):
    return {MINI_COUNT: len(_mini_levels(levels)), LEVEL_COUNT: len(levels)}
