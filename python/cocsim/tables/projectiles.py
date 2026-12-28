"""Projectile rows, and the projectile lists of whatever fires them."""
from cocsim.content import table
from cocsim.tables.ability_ids import split_list
from cocsim.tables.common import entities, flag, gid_of, gids, minus_1, not_flag, num, percent, scalars, spread, tile, typed


def _squared_range(v):
    """The square of a distance in 1/512 tiles; from a cell of 9043 up, the largest int."""
    if num(v) >= 9043:
        return 0x7FFFFFFF
    return tile(v) ** 2 if num(v) > 0 else tile(v)


COLUMNS = {
    **typed(num, {0x8C: "StartOffset", 0x98: "StopToTargetTime", 0x9C: "SlowdownDefencePercent", 0xB0: "FixedTravelTime",
                  0xB4: "MaxTravelTime", 0xB8: "DamageDelay", 0xD0: "MaxHitBuildings", 0xD4: "MaxHitObjects"}),
    **typed(flag, {0x90: "RandomHitPositionOnCharacters", 0x91: "SmallRandomHitPositionOnBuildings",
                   0x93: "SnapTargetToPassable", 0x94: "UseNormalizeLenghtFix", 0x97: "SmoothDamage",
                   0xAC: "SpellsBoostedByParent", 0xD8: "ReturningProjectile", 0xE4: "HasBunkerTroops",
                   0xE5: "HitsGroundAndAir", 0xE7: "RopePull", 0xE8: "ScaleDamageByDistance"}),
    **typed(tile, {0x88: "Speed", 0xCC: "PenetratingHitBoxWidth"}),
    0x92: ("DontTrackTarget", not_flag), 0xA0: ("HitSpell", gid_of("spells")),
    0xC8: ("MaxBounceDistance", _squared_range), 0x110: ("BounceDamageReductionPercent", percent)}
# 0 without a HitSpell
HIT_SPELL_COLUMNS = {0xA8: ("HitSpellLevel", minus_1), 0x95: ("HitSpellInheritAffectType", flag),
                     0x96: ("HitSpellEffectAtAirTargetHeight", flag)}

# ScaleDamageByDistance: one value per step; + 0xC: their count
SCALE_STEPS = {0xF0: "ScaleDamageByDistanceTimePercents", 0x100: "ScaleDamageByDistanceScalePercents"}

# A shooter's lists, entry k of `Projectile`; those of its second column are 0x100 further on.
LIST = 0x10100          # + 4k: present, tracks its target, TargetPosRandomRadius, PullTarget; + 0xF0: the count
LIST_GIDS = 0x10600     # + k: the projectile's id
LIST_MAX = 8
HP_STEPS = 0x10300      # + i: ProjectileVariantByTargetMaxHP; + 0xF0: the count


def level_rows():
    """{id: {offset: [value]}}"""
    out = {}
    for gid, (first, *_) in entities("projectiles"):
        row = scalars(first, COLUMNS)
        row.update(scalars(first, HIT_SPELL_COLUMNS) if first.get("HitSpell") else dict.fromkeys(HIT_SPELL_COLUMNS, 0))
        radius = tile(first.get("RetargetRadius")) if first.get("DontTrackTarget") is not True else 0
        row[0xDC] = radius
        row[0xE0] = num(first.get("RetargetTimer")) if radius >= 1 else 0
        out[gid] = {off: [v] for off, v in row.items()}
        for off, col in SCALE_STEPS.items():
            steps = [num(s) for s in split_list(first.get(col))]
            out[gid].update({off: steps or [0], off + 0xC: [len(steps)]})
    return out


def list_columns(levels, columns=("Projectile", "AltProjectile")):
    """The projectile lists of a shooter's level rows."""
    projectiles, ids, row = table("projectiles"), gids("projectiles"), {}
    for alt, col in enumerate(columns):
        lists = [split_list(lv.get(col))[:LIST_MAX] for lv in levels]
        base = LIST + 0x100 * alt
        row[base + 0xF0] = [len(names) for names in lists]
        row.update(spread(LIST_GIDS + 0x100 * alt, [[ids.get(n, 0) for n in names] for names in lists]))
        shots = [[projectiles.get(n, [{}])[0] for n in names] for names in lists]
        row.update(spread(base, [[1] * len(names) for names in lists], 4))
        row.update(spread(base + 1, [[not_flag(s.get("DontTrackTarget")) for s in of] for of in shots], 4))
        row.update(spread(base + 2, [[num(s.get("TargetPosRandomRadius")) for s in of] for of in shots], 4))
        row.update(spread(base + 3, [[flag(s.get("PullTarget")) for s in of] for of in shots], 4))
    steps = [[num(s) for s in split_list(lv.get("ProjectileVariantByTargetMaxHP"))] for lv in levels]
    row[HP_STEPS + 0xF0] = [len(s) for s in steps]
    row.update(spread(HP_STEPS, steps))
    return row


def pulls_target(name):
    """Whether the projectile drags what it hits."""
    return flag(table("projectiles").get(name, [{}])[0].get("PullTarget"))
