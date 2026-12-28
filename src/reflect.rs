//! Damage reflection: what a unit or its abilities send back to whoever hit it.
use super::ability::{data_has_property, immunity_check, reflect_behavior, reflects_damage_flag};
use super::ability_arrow::ArrowCalls;
use super::area_hit::targetable;
use super::hit::{HitCalls, hit};
use super::mem::{Mem, Ptr, R};
use super::object::{hp_0_test, modifier_lookup};
use super::shot::pdata;
use super::fire_aim::Projectile;
use super::shot_object::{aim_at, aim_track, construct, launch};
use super::vt::{flies, x, y};

const SLOTS: usize = 16;
const TIMES: u64 = 0x80;

/// `combat` was just hit by `src` for `dmg`.
pub fn reflects_damage(c: &mut impl HitCalls, combat: Ptr, src: Ptr, dmg: i32) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if !hp_0_test(c, owner)? || src == 0 || c.i32(combat, 0x278, "combat+0x278")? >= 1
        || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0 || !hp_0_test(c, src)? || !targetable(c, src)? {
        return Ok(());
    }
    let mods = modifier_lookup(c, owner)?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if !reflects_damage_flag(c, mods, data)? {
        return Ok(());
    }
    if mods == 0 || !immunity_check(c, mods, 0x1a)? || reflect_behavior(c, mods)? != 1 {
        return c.reflect_answer(combat, src, dmg);
    }
    if dmg > 0 && matches!(c.get_type(src)?, 0 | 1 | 9) {
        c.abilities_reflect(mods, src, dmg)?;
    }
    Ok(())
}

pub fn abilities_reflect(c: &mut impl ArrowCalls, mods: Ptr, src: Ptr, dmg: i32) -> R<()> {
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        reflect_a_hit(c, ab, src, dmg)?;
    }
    Ok(())
}

fn reflect_a_hit(c: &mut impl ArrowCalls, ab: Ptr, src: Ptr, dmg: i32) -> R<()> {
    if dmg < 1 || c.u8(ab, 0xca, "ability+0xca active")? == 0 {
        return Ok(());
    }
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    if !data_has_property(c, d, 0x16)? || c.u8(d, 0x25e, "ability data+0x25e ReflectsDamage")? == 0 {
        return Ok(());
    }
    let table = c.ptr(ab, 0xc0, "ability+0xc0 reflect table")?;
    if table == 0 {
        return Ok(());
    }
    let cooldown = c.i32(d, 0x298, "ability data+0x298 ReflectCooldownMS")?;
    let clock = c.i32(ab, 0xf0, "ability+0xf0 clock")?;
    let mut slots = read_table(c, table)?;
    if cooldown > 0 {
        match slot_of(&slots, src) {
            Some(i) if clock.wrapping_sub(slots[i].1) < cooldown => return Ok(()),
            Some(_) => {}
            None if free_slot(&slots, |o| hp_0_test(c, o))?.is_none() => return Ok(()),
            None => {}
        }
    }
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    if data_has_property(c, d, 0x18)? {
        let r = c.i32(d, 0x294, "ability data+0x294 ReflectedRange")?;
        let (dx, dy) = (x(c, owner)?.wrapping_sub(x(c, src)?), y(c, owner)?.wrapping_sub(y(c, src)?));
        if (r.wrapping_mul(r) as u32) < dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32 {
            return Ok(());
        }
    }
    let hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
    if data_has_property(c, d, 0x29)? && hp != 0 {
        let heal = c.i32(d, 0x2c0, "ability data+0x2c0 HealOnReflect")?;
        hit(c, hp, heal.wrapping_neg(), 0, owner)?;
    }
    if data_has_property(c, d, 0x17)? && c.i32(d, 0x290, "ability data+0x290 ReflectedDamage")? > 0 {
        reflect_projectile(c, d, owner, hp, src)?;
    }
    if cooldown >= 1 && set_time(&mut slots, src, clock, |o| hp_0_test(c, o))? {
        write_table(c, table, &slots)?;
    }
    Ok(())
}

/// Fires the reflect projectile from the owner at the attacker.
fn reflect_projectile(c: &mut impl ArrowCalls, d: Ptr, owner: Ptr, hp: Ptr, src: Ptr) -> R<()> {
    let def = c.ptr(d, 0x2a0, "ability data+0x2a0 ReflectProjectile")?;
    if def == 0 {
        return Ok(());
    }
    let gid = c.i32(def, 0x18, "ProjectileData+0x18 GlobalID")? as u32;
    let tracks = c.pdata(gid, 0x92, "ProjectileData+0x92 tracks")? != 0;
    let pd = pdata(c, &Projectile { tracks, spread: 0, pull: false, gid, drawn: (0, 0) })?;
    let dmg = c.i32(d, 0x290, "ability data+0x290 ReflectedDamage")?;
    let team = if hp == 0 { -1 } else { c.i32(hp, 0x14, "hp+0x14 team")? };
    let flyer = flies(c, src)?;
    let s = (x(c, owner)?, y(c, owner)?);
    let mut pr = construct(c, &pd, owner)?;
    launch(c, &mut pr, &pd, owner, s.0, s.1)?;
    let at = (x(c, src)?, y(c, src)?);
    aim_at(c, &mut pr, &pd, at, team, flyer)?;
    pr.set_i32(0x198, dmg);
    if tracks {
        aim_track(c, &mut pr, &pd, s, 0, src)?;
    }
    c.add_projectile(pr);
    Ok(())
}

/// A cooldown table (0xc0 bytes): 16 attackers at +0, their ability-clock times at +0x80.
pub type Table = [(Ptr, i32); SLOTS];

fn read_table(c: &mut impl Mem, table: Ptr) -> R<Table> {
    let mut t = [(0, 0); SLOTS];
    for (i, s) in t.iter_mut().enumerate() {
        *s = (c.ptr(table, 8 * i as u64, "reflect table attacker")?, c.i32(table, TIMES + 4 * i as u64, "reflect table time")?);
    }
    Ok(t)
}

fn write_table(c: &mut impl Mem, table: Ptr, t: &Table) -> R<()> {
    for (i, &(o, time)) in t.iter().enumerate() {
        c.write(table + 8 * i as u64, 8, o, "reflect table attacker")?;
        c.write(table + TIMES + 4 * i as u64, 4, time as u32 as u64, "reflect table time")?;
    }
    Ok(())
}

/// Activating or deactivating an ability empties its cooldown table.
pub(super) fn clear_table(c: &mut impl Mem, table: Ptr) -> R<()> {
    write_table(c, table, &[(0, 0); SLOTS])
}

fn slot_of(t: &Table, obj: Ptr) -> Option<usize> {
    t.iter().position(|s| s.0 == obj)
}

/// The first slot that is empty or whose attacker is dead.
fn free_slot(t: &Table, mut alive: impl FnMut(Ptr) -> R<bool>) -> R<Option<usize>> {
    for (i, s) in t.iter().enumerate() {
        if s.0 == 0 || !alive(s.0)? {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

/// Takes the first free slot when `obj` has none. Returns false when the table is full.
pub fn set_time(t: &mut Table, obj: Ptr, time: i32, alive: impl FnMut(Ptr) -> R<bool>) -> R<bool> {
    let Some(i) = slot_of(t, obj).map_or_else(|| free_slot(t, alive), |i| Ok(Some(i)))? else { return Ok(false) };
    t[i] = (obj, time);
    Ok(true)
}
