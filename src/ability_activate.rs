//! Activates a special ability and applies its immediate effects. Properties that no recorded ability uses yet stop as
//! `missing`.
use super::ability::data_has_property;
use super::dash_scan::HIT_LIST;
use super::forced_drop::forced_drop;
use super::ability_arrow::{ArrowCalls, activation_projectiles};
use super::ability_spell::ability_spells;
use super::hit::{HitCalls, hit};
use super::layout::Ability;
use super::mem::{ADDR_MASK, Mem, Ptr, R};
use super::object::{combat_getter, hitpoint_getter, hp_0_test, modifier_lookup, movement_getter};
use super::reflect::clear_table;
use super::shot_object::{run_hit_list, run_reflect_table};
use super::target_tests::is_hero;

fn data(c: &mut impl Mem, ab: Ptr) -> R<Ptr> {
    c.ptr(ab, 0x18, "ability+0x18 data")
}

pub(super) fn prop(c: &mut impl Mem, ab: Ptr, p: i32) -> R<bool> {
    let d = data(c, ab)?;
    data_has_property(c, d, p)
}

pub(super) fn lv_word(c: &mut impl Mem, ab: Ptr, off: u64, lvl: Option<i32>) -> R<i32> {
    let head = c.view::<Ability>(ab).filter(|a| a.levels() >> 48 & 0xff != 0xff).map(|a| (a.levels() & ADDR_MASK, a.level()));
    if let Some((lv, own)) = head {
        return Ok(c.level_word(lv, off, lvl.unwrap_or(own), "SpecialAbilityData level column")? as i32);
    }
    let lv = c.ptr(ab, 0x10, "ability+0x10 level data")?;
    let lvl = match lvl {
        Some(l) => l,
        None => c.i32(ab, 0x58, "ability+0x58 level")?,
    };
    Ok(c.level_word(lv, off, lvl, "SpecialAbilityData level column")? as i32)
}

pub(super) fn lv_u8(c: &mut impl Mem, ab: Ptr, off: u64) -> R<u8> {
    Ok(lv_word(c, ab, off, None)? as u8)
}

pub(super) fn lv_i32(c: &mut impl Mem, ab: Ptr, off: u64) -> R<i32> {
    lv_word(c, ab, off, None)
}

pub(super) fn extra_abilities(c: &mut impl Mem, ab: Ptr) -> R<i32> {
    lv_word(c, ab, 0xb8, None)
}

/// A new dash starts with an empty hit list, and a reflect ability with a fresh cooldown table.
fn hit_records(c: &mut impl ArrowCalls, ab: Ptr, owner: Ptr) -> R<()> {
    if prop(c, ab, 0x31)? {
        let mut list = c.ptr(ab, HIT_LIST, "ability+0xb8 hit list")?;
        if list == 0 {
            // Allocated here when the simulator runs on its own.
            list = run_hit_list(c.i32(owner, 0x30, "obj+0x30 gid")? as u32);
            c.write(list, 8, list + 0x10, "dash hit list data")?;
            c.set_i32(list, 8, 0, "dash hit list capacity")?;
            c.write(ab + HIT_LIST, 8, list, "ability+0xb8 hit list")?;
        }
        c.set_i32(list, 0xc, 0, "dash hit list count")?;
    }
    if prop(c, ab, 0x16)? {
        let mut table = c.ptr(ab, 0xc0, "ability+0xc0 reflect table")?;
        if table == 0 {
            // The game allocates this table. The simulator reserves one for each new reflecting unit.
            table = run_reflect_table(c.i32(owner, 0x30, "obj+0x30 gid")? as u32);
            c.i32(table, 0, "reflect table (run reserve)")?;
            c.write(ab + 0xc0, 8, table, "ability+0xc0 reflect table")?;
        }
        clear_table(c, table)?;
    }
    Ok(())
}

pub fn activate(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    c.set_i32(ab, 0x130, 0, "ability+0x130")?;
    c.set_i32(ab, 0x128, -1, "ability+0x128")?;
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && extra_abilities(c, ab)? > 0 {
        c.extra_abilities(ab, mods)?;
    }
    hit_records(c, ab, owner)?;
    let d = data(c, ab)?;
    if c.i32(d, 0x268, "ability data+0x268")? > 0 {
        c.write(ab + 8, 1, 0, "ability+0x8")?;
        c.write(ab, 8, 0, "ability+0x0")?;
    }
    let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
    if combat != 0 {
        let t = c.ptr(combat, 0x28, "combat+0x28 target")?;
        c.write(ab + 0x30, 8, t, "ability+0x30 target at activation")?;
    }
    let mov = movement_getter(c, owner)?;
    if mov != 0 {
        if prop(c, ab, 8)? {
            let v = c.i32(d, 0x58, "ability data+0x58 Speed")?;
            set_speed(c, mov, SPEED_BASE, v)?;
        }
        if prop(c, ab, 0x37)? {
            let own = c.i32(d, 0x94, "ability data+0x94 SpeedBoost")?;
            let v = active_speed_boost(c, ab, own)?;
            set_speed(c, mov, SPEED_BONUS, v)?;
        }
        if prop(c, ab, 0xb)? && c.u8(d, 0x25b, "ability data+0x25b")? != 0 {
            c.ability_leap(owner, 3_600_000)?;
        }
    }
    // Stuns the current combat target for the ability's stun time, in 64 ms ticks.
    if prop(c, ab, 0x4e)? && combat != 0 {
        let t = c.ptr(combat, 0x28, "combat+0x28 target")?;
        if t != 0 {
            let ms = c.i32(d, 0x98, "ability data+0x98 StunTargetOnActivateTime")?;
            super::spell_status::apply_stun(c, t, ms / 64)?;
        }
    }
    ability_spells(c, ab)?;
    let alive = hp_0_test(c, owner)?;
    super::ability_grant::grants(c, ab, alive)?;
    heal_on_activation(c, ab, owner, alive)?;
    if lv_u8(c, ab, 0x2d8)? != 0 || resets_target(c, ab)? {
        retarget_reset(c, ab)?;
    }
    set_active(c, ab, owner)?;
    if prop(c, ab, 0x3e)? {
        let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
        c.health_override(hp)?;
    }
    activation_projectiles(c, ab)?;
    untargetable_and_rider(c, ab, owner, true)?;
    if super::hero_recall::recalls(c, ab)? {
        c.recall_open(ab)?;
    }
    if prop(c, ab, 0x5e)? {
        c.dash(ab)?;
    }
    Ok(())
}

/// Toggles the ability's untargetable state and, for the Angry Jelly, the rider flag on its master.
pub(super) fn untargetable_and_rider(c: &mut impl Mem, ab: Ptr, owner: Ptr, on: bool) -> R<()> {
    let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
    if prop(c, ab, 0x3c)? && combat != 0 {
        c.set_i32(combat, 0x278, if on { 54000 } else { 0 }, "combat+0x278 untargetable")?;
    }
    if prop(c, ab, 0x3d)? {
        let own = combat_getter(c, owner)?;
        let master = c.ptr(own, 0x498, "combat+0x498 master")?;
        if master != 0 {
            c.write(master + 0x220, 1, on as u64, "char+0x220 ridden")?;
        }
    }
    Ok(())
}

pub(super) const SPEED_BASE: u64 = 0xa0;
pub(super) const SPEED_BONUS: u64 = 0xa4;

/// Movement speeds are stored as value * 16 / 1000.
pub(super) fn set_speed(c: &mut impl Mem, mov: Ptr, off: u64, v: i32) -> R<()> {
    c.set_i32(mov, off, v.wrapping_shl(4) / 1000, "mov speed (ability)")
}

/// `start` raised to the +0x94 of every active (+0xca) property-0x37 ability of `ab`'s component (+0x50).
pub(super) fn active_speed_boost(c: &mut impl Mem, ab: Ptr, start: i32) -> R<i32> {
    let comp = c.ptr(ab, 0x50, "ability+0x50 component")?;
    if comp == 0 {
        return Ok(start);
    }
    let mut v = start;
    for other in c.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")? {
        if c.u8(other, 0xca, "ability+0xca active")? != 0 && prop(c, other, 0x37)? {
            let d = data(c, other)?;
            v = v.max(c.i32(d, 0x94, "ability data+0x94 SpeedBoost")?);
        }
    }
    Ok(v)
}

/// Heals only once per ability.
pub(super) fn heal_on_activation(c: &mut impl HitCalls, ab: Ptr, owner: Ptr, alive: bool) -> R<()> {
    if c.u8(ab, 0xc8, "ability+0xc8 healed")? != 0 {
        return Ok(());
    }
    if prop(c, ab, 0x28)? {
        let d = data(c, ab)?;
        let heal = c.i32(d, 0x2bc, "ability data+0x2bc HealOnActivation")?.wrapping_mul(100);
        let heal = heal_percent(c, owner, heal)?;
        let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
        if !alive && c.get_type(owner)? == 1 {
            let max = c.i32(hp, 0x1c, "hp+0x1c max")?;
            c.revive(owner, if max == 0 { 0 } else { heal.wrapping_mul(100) / max })?;
        } else {
            hit(c, hp, heal.wrapping_neg(), 0, owner)?;
        }
    }
    if lv_u8(c, ab, 0x168)? != 0 && c.get_type(owner)? == 1 && hp_0_test(c, owner)? {
        let lv = c.ptr(ab, 0x10, "ability+0x10 level data")?;
        gear_heal(c, owner, lv)?;
    }
    c.write(ab + 0xc8, 1, 1, "ability+0xc8 healed")
}

/// Returns whether the worn equipment healed the character.
pub(super) fn gear_heal(c: &mut impl HitCalls, ch: Ptr, ability: Ptr) -> R<bool> {
    let hp = hitpoint_getter(c, ch)?;
    if hp == 0 {
        return Ok(false);
    }
    let heal = c.gear_heal(ch, ability)?;
    if heal < 1 {
        return Ok(false);
    }
    let heal = heal_percent(c, ch, heal)?;
    hit(c, hp, heal.wrapping_mul(-100), 0, ch)?;
    Ok(true)
}

fn heal_percent(c: &mut impl Mem, owner: Ptr, heal: i32) -> R<i32> {
    let combat = combat_getter(c, owner)?;
    let pct = if combat != 0 { c.i32(combat, 0x4cc, "combat+0x4cc heal percent")? } else { 100 };
    Ok(if pct != 100 { pct.wrapping_mul(heal) / 100 } else { heal })
}

pub(super) fn resets_target(c: &mut impl Mem, ab: Ptr) -> R<bool> {
    let mut any = false;
    for p in [0, 3, 0xb, 5, 6, 0x26, 0x3b, 0x3d] {
        any |= prop(c, ab, p)?;
    }
    Ok(any && !prop(c, ab, 0x40)?)
}

pub(super) fn retarget_reset(c: &mut impl Mem, ab: Ptr) -> R<()> {
    let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
    if combat == 0 {
        return Ok(());
    }
    if c.i32(ab, 0x100, "ability+0x100")? == -1 && c.u8(ab, 0x5c, "ability+0x5c")? == 0 {
        c.write(ab + 0x5c, 1, 1, "ability+0x5c")?;
        c.set_i32(combat, 0x240, 0, "combat+0x240 targets taken")?;
    }
    forced_drop(c, combat, 1, false, false)?;
    c.set_i32(combat, 0x140, 0, "combat+0x140")
}

pub(super) fn set_active(c: &mut impl Mem, ab: Ptr, owner: Ptr) -> R<()> {
    if c.u8(ab, 0xca, "ability+0xca active")? != 0 {
        return Ok(());
    }
    c.write(ab + 0xca, 1, 1, "ability+0xca active")?;
    let now = c.i32(ab, 0xf0, "ability+0xf0 clock")?;
    c.set_i32(ab, 0x100, now, "ability+0x100 activated at")?;
    c.set_i32(ab, 0x104, now, "ability+0x104 cooldown start")?;
    let n = c.i32(ab, 0x114, "ability+0x114 activations")?.wrapping_add(1);
    c.set_i32(ab, 0x114, n, "ability+0x114 activations")?;
    c.set_i32(ab, 0xf4, 0, "ability+0xf4 active clock")?;
    let combat = c.ptr(ab, 0x40, "ability+0x40 combat")?;
    if combat != 0 {
        let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
        let v = c.i32(combat, 0x110, "combat+0x110")?;
        c.set_i32(ab, 0x10c, v, "ability+0x10c")?;
        let v = c.i32(hp, 0x20, "hp+0x20 hp")?;
        c.set_i32(ab, 0x108, v, "ability+0x108 hp at activation")?;
        let v = c.i32(hp, 0x110, "hp+0x110")?;
        c.set_i32(ab, 0x110, v, "ability+0x110")?;
        if prop(c, ab, 0x79)? {
            super::ammo::refill(c, combat)?;
        }
    }
    if lv_i32(c, ab, 0x160)? > 0 {
        let start = c.i32(ab, 0x104, "ability+0x104")?;
        share_activations(c, ab, n, start)?;
    }
    if is_hero(c, owner)? {
        c.write(owner + 0x170, 8, 0, "char+0x170")?;
    }
    Ok(())
}

/// Every limited-use ability of the component takes the same activation count and cooldown start.
pub(super) fn share_activations(c: &mut impl Mem, ab: Ptr, n: i32, start: i32) -> R<()> {
    let comp = c.ptr(ab, 0x50, "ability+0x50 component")?;
    for other in c.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")? {
        if lv_i32(c, other, 0x160)? != 0 {
            c.set_i32(other, 0x114, n, "ability+0x114 activations")?;
            c.set_i32(other, 0x104, start, "ability+0x104 cooldown start")?;
        }
    }
    Ok(())
}
