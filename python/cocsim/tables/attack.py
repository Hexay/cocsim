"""Damage and timing of an attack item, derived from its CSV columns. Times are in ms, damage in 1/100."""
from cocsim.tables.common import hundredths, num


def _burst_part(dps, shots, delay, ms):
    """One shot's damage of a burst, over the cycle in whole 64 ms ticks (`ms` rounded up, the delays down)."""
    span = ((ms + 63) // 64 + (shots - 1) * delay // 64) * 64
    return int(dps * span * 100 / (shots * 1000))


def _timing(lv):
    """(hit time, alt hit time, cooldown) of one level row."""
    speed, alt_mode = num(lv.get("AttackSpeed")), lv.get("AltAttackMode") is True
    alt_speed = num(lv.get("AltAttackSpeed"))
    if alt_mode and alt_speed == 0:
        alt_speed = speed
    cd = num(lv.get("CoolDownOverride"))
    if cd == 0:
        # a healing item (negative Damage or DPS) keeps 200 ms of hit time, others 1500
        keep = 200 if (hundredths(lv.get("Damage")) | num(lv.get("DPS"))) < 0 else 1500
        cd = 0 if speed <= keep else speed - keep
    return speed - cd, alt_speed - (num(lv.get("AltCoolDownOverride")) or cd), cd


def _damage(lv):
    if not num(lv.get("DPS")):
        main = hundredths(lv.get("Damage"))
        return main, main, hundredths(lv.get("DamageLv2")), hundredths(lv.get("DamageLv3"))
    dps, (hit, alt_hit, cd) = num(lv.get("DPS")), _timing(lv)

    def part(d, ms, burst):
        shots = num(lv.get(burst + "BurstCount"))
        return int(d * ms / 10) if shots < 2 else _burst_part(d, shots, num(lv.get(burst + "BurstDelay")), ms)
    return (part(dps, hit + cd, ""), part(num(lv.get("AltDPS")) or dps, alt_hit + cd, "Alt"),
            int(num(lv.get("DPSLv2")) * (hit + cd) / 10), int(num(lv.get("DPSLv3")) * (hit + cd) / 10))


def damage_rows(levels):
    """Damage, alternative damage, and damage at the second and third level of an increasing attack. The alternative attack
    lasts its own hit time plus the main cooldown."""
    rows = [_damage(lv) for lv in levels]
    return {o: [r[i] for r in rows] for i, o in enumerate((0x24, 0x28, 0x108, 0x10C))}


def timing_rows(levels):
    """Hit time, alternative hit time and cooldown."""
    rows = [_timing(lv) for lv in levels]
    return {o: [r[i] for r in rows] for i, o in enumerate((0x18, 0x1C, 0x20))}
