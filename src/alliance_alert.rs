//! When a defender is fired upon, nearby attackers are alerted and drop their targets.
use super::area_hit::AreaCalls;
use super::find_target::FindTargetCalls;
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup};
use super::ability::{cooldown_override, immunity_check, wind_up_override};
use super::price::d2;
use super::range::level_index;
use super::step::TARGET;
use super::valid::valid;
use super::vt::{x, y};

const ALERT: u64 = 0x23c;
const PROVOKED: u64 = 0x27f;

pub fn alliance_alert(c: &mut (impl FindTargetCalls + AreaCalls), victim: Ptr, shooter: Ptr) -> R<()> {
    let owner = c.ptr(victim, 8, "combat+0x8 owner")?;
    let hp = hitpoint_getter(c, owner)?;
    if hp == 0 || c.i32(hp, 0x14, "hitpoint+0x14 team")? == 1 || c.i32(victim, ALERT, "combat+0x23c alert")? > 0
        || c.get_type(owner)? != 1 || c.get_type(shooter)? != 1
    {
        return Ok(());
    }
    let close_only = c.global_u8(0x63a)? != 0;
    let r_close = c.global_i32(0x274)?;
    let centre = (c.i32(owner, 0x20, "obj+0x20 x")?, c.i32(owner, 0x24, "obj+0x24 y")?);
    let radius = c.global_i32(0x1ec)?;
    for cand in super::grid::characters(c, centre, radius)? {
        let hp = hitpoint_getter(c, cand)?;
        if hp == 0 || c.i32(hp, 0x14, "hitpoint+0x14 team")? != 0 || c.i32(hp, 0x20, "hitpoint+0x20 hp")? <= 0 {
            continue;
        }
        if close_only {
            let at = (x(c, shooter)?, y(c, shooter)?);
            c.set_i32(victim, 0xa8, at.0, "+0xa8 aim x (alert)")?;
            c.set_i32(victim, 0xac, at.1, "+0xac aim y (alert)")?;
            let pos = (c.i32(cand, 0x20, "obj+0x20 x")?, c.i32(cand, 0x24, "obj+0x24 y")?);
            if d2(at, pos) >= r_close.wrapping_mul(r_close) {
                continue;
            }
        }
        let combat = combat_getter(c, cand)?;
        if combat != 0 {
            provoke(c, combat, shooter, owner)?;
        }
    }
    Ok(())
}

fn provoke(c: &mut impl FindTargetCalls, combat: Ptr, shooter: Ptr, victim: Ptr) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mut pt = c.ptr(combat, 0x230, "combat+0x230 PreferredTarget")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x12)? {
        pt = c.ability_preferred_target(mods)?;
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if pt != 0 {
        let def = c.ptr(owner, 0x18, "obj+0x18 data")?;
        if c.def_word(def, 0x420, "CharacterData+0x420")? & 0xff == 0 && c.u8(data, 0x104, "data+0x104")? == 0 {
            return Ok(());
        }
    }
    if owner != victim && c.i32(combat, ALERT, "combat+0x23c alert")? > 0 {
        return Ok(());
    }
    if c.global_u8(0x306)? != 0 && (!valid(c, combat, shooter)? || !c.layer_test(combat, shooter)?) {
        return Ok(());
    }
    let n = c.i32(combat, 0x24, "combat+0x24 slots")?;
    for i in 0..n.max(0) as u64 {
        let t = c.ptr(combat + 8 * i, TARGET, "slot target")?;
        if t != 0 && c.get_type(t)? == 1 {
            return Ok(());
        }
    }
    let def = c.ptr(shooter, 0x18, "obj+0x18 data")?;
    let guardian = c.get_type(shooter)? == 1 && c.def_word(def, 0x234, "CharacterData+0x234")? != 0;
    let time = if guardian { attack_time(c, shooter)?.max(1000) } else { 1000 };
    c.write(combat + PROVOKED, 1, 1, "+0x27f provoked")?;
    let a = c.i32(combat, ALERT, "combat+0x23c alert")?.max(time);
    c.set_i32(combat, ALERT, a, "+0x23c alert")
}

/// Attack time plus cooldown, each with its ability override.
pub(super) fn attack_time(c: &mut impl FindTargetCalls, shooter: Ptr) -> R<i32> {
    let combat = combat_getter(c, shooter)?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mods = modifier_lookup(c, shooter)?;
    let wind = if mods != 0 && immunity_check(c, mods, 3)? {
        wind_up_override(c, mods)?
    } else {
        let level = c.ptr(shooter, 8, "obj+0x8 level")?;
        let alt = c.i32(combat, 0x2ac, "combat+0x2ac alt modes")? >> (level_index(c, level)? & 31) & 1 != 0;
        c.i32(data, if alt { 0x1c } else { 0x18 }, "data+0x18 / +0x1c attack time")?
    };
    let cool = if mods != 0 && immunity_check(c, mods, 2)? {
        cooldown_override(c, mods)?
    } else {
        c.i32(data, 0x20, "data+0x20 cooldown")?
    };
    Ok(wind.wrapping_add(cool))
}
