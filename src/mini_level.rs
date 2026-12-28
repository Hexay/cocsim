//! Supercharges: a building's extra mini levels, which add to its hitpoints, damage and projectile spell damage.
use super::ability::immunity_check;
use super::hit::HitCalls;
use super::mem::{Mem, Ptr, R, missing};
use super::object::modifier_lookup;
use super::range::level_index;
use super::strike::ramp_stage;
use serde_json::Value;

/// BuildingData +0x5a8, served as the MiniLevelData's level count (+0x70), 0 without one
const MINI: u64 = 0x5a8;
/// BuildingData +0xf8 level count
const LEVELS: u64 = 0xf8;
/// pseudo offset of the MiniLevelData arrays in the BuildingData's level columns
const COLUMNS: u64 = 0x12000;
const HITPOINTS: u64 = 0xd0;
const DPS: u64 = 0xd8;
const DPS_LV2: u64 = 0xe0;
const DPS_LV3: u64 = 0xe8;
const ALT_DPS: u64 = 0xf0;
const SPELL_BOOST: u64 = 0xf8;

fn number(v: &Value) -> Option<i32> {
    v.as_i64().or_else(|| v.as_f64().map(|f| f as i64)).map(|n| n as i32)
}

/// Returns -1 without mini level data or below the building's last level, and is capped at the last mini level.
pub fn loaded(c: &mut impl Mem, data: Ptr, lvl: i32, j: &Value) -> R<i32> {
    let Some(want) = number(&j["minilvl"]).or_else(|| number(&j["m_currentMiniLevel"])) else { return Ok(-1) };
    if want < 0 {
        return Ok(want);
    }
    let n = c.def_word(data, MINI, "BuildingData +0x5a8 MiniLevels")? as i32;
    if n == 0 || lvl < c.def_word(data, LEVELS, "BuildingData +0xf8 level count")? as i32 - 1 {
        return Ok(-1);
    }
    Ok(want.min(n - 1))
}

fn column(c: &mut impl Mem, bld: Ptr, mini: i32, off: u64, what: &str) -> R<i32> {
    let data = c.ptr(bld, 0x18, "bld+0x18 data")?;
    Ok(c.level_word(data, COLUMNS + off, mini, what)? as i32)
}

fn index(c: &mut impl Mem, bld: Ptr) -> R<Option<i32>> {
    Ok(Some(c.i32(bld, 0x22c, "bld+0x22c mini level")?).filter(|&m| m >= 0))
}

pub fn hitpoints(c: &mut impl Mem, bld: Ptr) -> R<i32> {
    match index(c, bld)? {
        Some(m) => column(c, bld, m, HITPOINTS, "MiniLevelData +0xd0 Hitpoints"),
        None => Ok(0),
    }
}

/// Extra projectile spell damage from the mini level, 0 for anything but a building.
pub fn spell_boost(c: &mut impl Mem, owner: Ptr) -> R<i32> {
    if c.get_type(owner)? != 0 {
        return Ok(0);
    }
    match index(c, owner)? {
        Some(m) => column(c, owner, m, SPELL_BOOST, "MiniLevelData +0xf8 ProjectileSpellDamageBoost"),
        None => Ok(0),
    }
}

/// The mini level's DPS over one attack cycle, using the alternate mode or damage ramp stage values when those apply.
pub fn damage(c: &mut impl HitCalls, combat: Ptr, bld: Ptr) -> R<i32> {
    let Some(m) = index(c, bld)? else { return Ok(0) };
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let level = c.ptr(bld, 8, "obj+0x8 level")?;
    let idx = level_index(c, level)?;
    let alt = (c.i32(combat, 0x2ac, "combat+0x2ac alt-range bits")? as u32) >> (idx & 31) & 1 != 0;
    let mods = modifier_lookup(c, bld)?;
    for (prop, what) in [(0x42, "no burst count"), (0x43, "no burst delay"), (0x13, "no damage ramp")] {
        if mods != 0 && immunity_check(c, mods, prop)? {
            return missing(format!("unsupported {what} override in the supercharge damage"));
        }
    }
    let (off, shots, delay, hit) = if alt {
        (ALT_DPS, 0x1d4, 0x1d8, 0x1c)
    } else if c.u8(data, 0xd0, "data+0xd0 IncreasingDamage")? != 0 && c.u8(data, 0xd3, "data+0xd3 MultiTargets")? == 0 {
        (match ramp_stage(c, combat, bld, data)? { 2 => DPS_LV3, 1 => DPS_LV2, _ => DPS }, 0x1cc, 0x1d0, 0x18)
    } else {
        (DPS, 0x1cc, 0x1d0, 0x18)
    };
    let dps = column(c, bld, m, off, "MiniLevelData DPS")?;
    let ms = c.i32(data, 0x20, "data+0x20 cooldown")?.wrapping_add(c.i32(data, hit, "data hit time")?);
    let shots = c.i32(data, shots, "data BurstCount")?;
    if shots < 2 {
        return Ok(ms.wrapping_mul(dps) / 10);
    }
    let delay = c.i32(data, delay, "data BurstDelay")?;
    Ok(burst_part(dps, shots, delay, ms))
}

/// One shot's damage ×100 in a burst, with the cycle rounded up to whole 64 ms ticks and the shot delays rounded down.
pub fn burst_part(dps: i32, shots: i32, delay: i32, ms: i32) -> i32 {
    let up = if ms % 64 > 0 { ms - ms % 64 + 64 } else { ms };
    let waits = (shots - 1).wrapping_mul(delay);
    let span = up + (waits - waits % 64);
    if span == 0 || shots == 0 { 0 } else { dps.wrapping_mul(span).wrapping_mul(100) / shots.wrapping_mul(1000) }
}
