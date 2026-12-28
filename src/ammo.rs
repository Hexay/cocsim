//! Burst and ammo of abilities (Season 5 crafted defenses), and the troops a destroyed building releases for unused
//! ammo.
use super::ability::{ability_active_with_property, immunity_check, priority_max};
use super::building_spawn::{Crew, building_spawn};
use super::char_ctor::cdata;
use super::check_spawning::Kid;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::MoveCalls;
use super::object::{combat_getter, modifier_lookup};
use super::spell_summon::SUMMON;
use super::vt;
use std::collections::HashMap;

const AMMO: u64 = 0x9c;
/// Milliseconds of full damage reduction handed to the released troops.
const SHIELD_MS: i32 = 500;
const LEVEL_BY_TH: u64 = 0xe8;

pub fn burst_override(c: &mut impl Mem, mods: Ptr, prop: i32) -> R<i32> {
    priority_max(c, mods, prop, if prop == 0x42 { 0x3a4 } else { 0x3a8 })
}

pub fn ammo_override(c: &mut impl Mem, mods: Ptr) -> R<i32> {
    priority_max(c, mods, 0x79, 0x3ac)
}

pub fn refill(c: &mut impl Mem, combat: Ptr) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    let n = if mods != 0 && immunity_check(c, mods, 0x79)? {
        ammo_override(c, mods)?
    } else {
        let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
        c.i32(data, 0xf4, "data+0xf4 AmmoCount")?
    };
    if n > 0 { c.set_i32(combat, AMMO, n, "combat+0x9c ammo") } else { Ok(()) }
}

/// The row (+0x18) of the first active ability with `prop`.
fn first_row(c: &mut impl Mem, mods: Ptr, prop: i32) -> R<Option<Ptr>> {
    for a in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if a != 0 && ability_active_with_property(c, a, prop)? {
            return c.ptr(a, 0x18, "ability+0x18 data").map(Some);
        }
    }
    Ok(None)
}

/// The troops released for the ammo left in a destroyed building. `datas` maps a global id to its character data.
pub fn death_troops(c: &mut impl MoveCalls, bld: Ptr, datas: &HashMap<u32, Ptr>) -> R<Vec<Kid>> {
    let combat = combat_getter(c, bld)?;
    if combat == 0 {
        return Ok(Vec::new());
    }
    let (ammo, mods) = (c.i32(combat, AMMO, "combat+0x9c ammo")?, modifier_lookup(c, bld)?);
    if ammo < 1 || mods == 0 {
        return Ok(Vec::new());
    }
    let Some(uses) = first_row(c, mods, 0x7c)? else { return Ok(Vec::new()) };
    if c.u8(uses, 0x3d5, "ability row+0x3d5 UseRemainingAmmoOnDeath")? == 0 {
        return Ok(Vec::new());
    }
    let (Some(spell), Some(level)) = (first_row(c, mods, 0x6f)?, first_row(c, mods, 0x70)?) else { return Ok(Vec::new()) };
    let spell = c.ptr(spell, 0xc8, "ability row+0xc8 HitSpellOverride")?;
    let lvl = c.i32(level, 0xd0, "ability row+0xd0 HitSpellLevelOverride")?;
    if spell == 0 || lvl < 0 || lvl >= c.level_word(spell, 0xc8, 0, "SpellData+0xc8 level count")? as i32 {
        return Ok(Vec::new());
    }
    let hits = (c.level_word(spell, 0x178, lvl, "SpellData+0x178 NumberOfHits")? as i32).max(1);
    let rows = c.level_word(spell, SUMMON, lvl, "SpellData SummonTroop rows")? as u64;
    let mut out = Vec::new();
    for r in 0..rows {
        let at = SUMMON + 0x10 + 0x10 * r;
        let gid = c.level_word(spell, at, lvl, "SpellData SummonTroop gid")? as u32;
        let units = c.level_word(spell, at + 4, lvl, "SpellData+0x310 units")? as i32;
        let want = c.level_word(spell, at + 8, lvl, "SpellData+0x320 troop level")? as i32;
        let n = hits.wrapping_mul(ammo).wrapping_mul(units);
        if n > 0 {
            let Some(&data) = datas.get(&gid) else { return missing(format!("ammo CharacterData {gid} (no head)")) };
            out.extend(crew(c, bld, (data, gid), n, want)?);
        }
    }
    Ok(out)
}

/// Spawns `n` troops at the building's centre.
fn crew(c: &mut impl MoveCalls, bld: Ptr, troop: (Ptr, u32), n: i32, lvl: i32) -> R<Vec<Kid>> {
    if cdata(c, troop.0, LEVEL_BY_TH, "CharacterData+0xe8 UpgradeLevelByTH")? != 0 {
        return missing("unsupported level of a building's troop (UpgradeLevelByTH)");
    }
    let at = (vt::x(c, bld)?, vt::y(c, bld)?);
    building_spawn(c, bld, &Crew { troop, n, lvl, shield: SHIELD_MS, at, pattern: 0, leap: -1, team: -1, avatar: false })
}
