//! What a hit does to a target's hit points and counters, including alerting listeners and stacked healing. Cases not
//! yet supported stop with a missing input.
use super::ability::{blocked_hit_ability, damage_taken_add, immunity_check};
use super::ability_taken::damage_taken_counters;
use super::barrier::absorb;
use super::death_input::{lethal_ability, lethal_gate};
use super::heal_stack::heal_stack;
use super::hero_save::{DriverCalls, hero_lethal_save};
use super::hit_reduce::{full_block, reduce};
use super::hit_spawn::{building_spawn, spawn_on_damage};
use super::mem::{Mem, Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup};
use super::target_tests::is_hero;

pub const HP: u64 = 0x20;
pub const DAMAGE_TAKEN: u64 = 0x100;
pub const HITS_TAKEN: u64 = 0x110;
pub const REVIVED: u64 = 0x31;
const TICKS_SINCE_HIT: u64 = 0x2c;

/// The hitpoint words a hit owns (HP, damage taken, hits, revive, +0x128): a driver may keep them apart from the
/// image other readers see (run: they read t + 1, the hits run on their own copy).
pub trait HitCalls: DriverCalls {
    fn hp_read(&mut self, hp: Ptr, off: u64, n: usize, what: &str) -> R<u64> {
        self.read(hp + off, n, what)
    }
    fn hp_write(&mut self, hp: Ptr, off: u64, n: usize, v: u64, what: &str) -> R<()> {
        self.write(hp + off, n, v, what)
    }
    fn hp_i32(&mut self, hp: Ptr, off: u64, what: &str) -> R<i32> {
        Ok(self.hp_read(hp, off, 4, what)? as u32 as i32)
    }
    fn set_hp_i32(&mut self, hp: Ptr, off: u64, v: i32, what: &str) -> R<()> {
        self.hp_write(hp, off, 4, v as u32 as u64, what)
    }
    /// Raises a dead character with `pct` / 10000 of its health.
    fn revive(&mut self, _: Ptr, _: i32) -> R<()> { missing("unsupported revive during setup") }
    /// Releases `n` secondary troops of a damaged character.
    fn release_damaged(&mut self, _: Ptr, _: i32) -> R<()> { missing("unsupported units released by damage during setup") }
    /// The damage per second of each item a hero wears.
    fn gear_dps(&mut self, owner: Ptr) -> R<Vec<i32>> {
        let _ = owner;
        missing("unsupported hero equipment damage (char +0x200 / +0x210 not recorded)")
    }
    /// The total heal on activation from the worn items that belong to `ability`.
    fn gear_heal(&mut self, owner: Ptr, ability: Ptr) -> R<i32> {
        let _ = (owner, ability);
        missing("unsupported gear heal (char +0x200 items not recorded)")
    }
    /// The largest damage reduction among the entries whose delay has run out.
    fn reduction_max(&mut self, hp: Ptr) -> R<i32> {
        let _ = hp;
        missing("unsupported hp+0x68 reduction list")
    }
    /// The largest reduction added during this stage that the caller has yet to store.
    fn reduction_queued(&self, _: Ptr) -> i32 { 0 }
    fn death(&mut self, hp: Ptr) -> R<()> {
        let _ = hp;
        missing("unsupported death")
    }
    /// Returns whether the ability fired. A host that cannot activate abilities fires nothing.
    fn death_input(&mut self, ability: Ptr) -> R<bool> {
        let _ = ability;
        Ok(false)
    }
    /// Reflection by an ability, which may fire a projectile.
    fn abilities_reflect(&mut self, mods: Ptr, attacker: Ptr, damage: i32) -> R<()> {
        let _ = (mods, attacker, damage);
        missing("unsupported ReflectsDamage")
    }
    fn reflect_answer(&mut self, combat: Ptr, attacker: Ptr, damage: i32) -> R<()> {
        let _ = (combat, attacker, damage);
        missing("unsupported ReflectsDamage spike")
    }
    fn ability_update(&mut self, ab: Ptr) -> R<()> {
        let _ = ab;
        missing("unsupported ability update on damage taken (property=0x33)")
    }
    /// The pets whose master is `master`.
    fn master_pets(&mut self, master: Ptr) -> R<Vec<Ptr>> {
        let _ = master;
        missing("no recorded char+0x128 pets")
    }
    fn auto_hero_abilities(&mut self, level: Ptr) -> R<bool> {
        super::death_input::auto_hero_abilities(self, level)
    }
}

pub fn in_battle(c: &mut impl Mem, level: Ptr) -> R<bool> {
    let p = c.ptr(level, 0x58, "level+0x58 state")?;
    let s = c.i32(p, 0, "level state")? as u32;
    Ok(s < 6 && (0x2c >> s) & 1 != 0)
}

/// A listening unit without a target takes its attacker as the target.
fn alert(c: &mut impl Mem, combat: Ptr, src: Ptr) -> R<()> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if c.u8(data, 0x24d, "data+0x24d")? == 0 || c.ptr(combat, 0x28, "combat+0x28 target")? != 0 {
        return Ok(());
    }
    c.write(combat + 0x28, 8, src, "no +0x28 target word (alert)")
}

pub fn hit(c: &mut impl HitCalls, hp: Ptr, dmg: i32, src_gid: i32, src: Ptr) -> R<()> {
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    if !in_battle(c, level)? {
        return Ok(());
    }
    let mut dmg = dmg;
    if dmg < 0 && c.hp_i32(hp, HP, "hp+0x20 hp")? == 0 {
        return Ok(());
    }
    if dmg < 0 && c.i32(hp, 0x120, "hp+0x120 heal-cut timer")? >= 1 {
        dmg = (100 - c.i32(hp, 0x11c, "hp+0x11c heal cut")?).wrapping_mul(dmg) / 100;
    }
    let cb = combat_getter(c, owner)?;
    let shielded = cb != 0 && (c.i32(cb, 0x278, "combat+0x278")? > 0 || c.ptr(cb, 0x4a0, "combat+0x4a0")? != 0);
    let kept = if shielded && dmg > 0 { 0 } else { dmg };
    if c.u8(level, 0x483, "level+0x483")? != 0 {
        dmg = 0;
    } else if kept >= 1 {
        if full_block(c, hp)? {
            // A blocked hit matters only to certain active abilities.
            let mods = modifier_lookup(c, owner)?;
            if mods == 0 || !blocked_hit_ability(c, mods)? {
                return Ok(());
            }
            let absorbed = reduce(c, hp, kept, src, false)?;
            return absorb(c, mods, absorbed);
        }
    } else {
        dmg = kept;
    }
    if c.hp_read(hp, REVIVED, 1, "hp+0x31 revived")? != 0 {
        return Ok(());
    }
    let ty = c.get_type(owner)?;
    let ch = if ty == 1 { owner } else { 0 };
    if ch != 0 && c.i32(ch, 0x144, "char+0x144")? > 0 {
        return Ok(());
    }
    let mut d = if src_gid >= 1 && dmg < 0 { heal_stack(c, hp, dmg, src_gid)? } else { reduce(c, hp, dmg, src, true)? };
    let mut cur = c.hp_i32(hp, HP, "hp+0x20 hp")?;
    if ch != 0 {
        let mods = modifier_lookup(c, ch)?;
        if mods != 0 && d >= 1 && immunity_check(c, mods, 0x36)? {
            d = d.wrapping_add(damage_taken_add(c, mods)?).max(0);
        }
        // A lethal hit on a defender's enemy lets its abilities save it at 1 HP. They may heal, so HP is read again.
        if mods != 0 && d >= cur && c.ptr(level, 0x50, "level+0x50")? != 0 && lethal_gate(c, level, ch)?
            && c.i32(hp, 0x14, "hp+0x14 team")? == 0 && lethal_ability(c, mods, ch)? {
            let now = c.hp_i32(hp, HP, "hp+0x20 hp")?;
            if now <= d {
                d = now - 1;
            }
        }
        cur = c.hp_i32(hp, HP, "hp+0x20 hp")?;
        if cur >= 1 && d >= cur && c.i32(hp, 0x98, "hp+0x98 extra life")? <= 0 && is_hero(c, ch)?
            && hero_lethal_save(c, ch)? {
            return Ok(());
        }
        if mods != 0 && d > 0 && c.i32(hp, 0x14, "hp+0x14 team")? == 0 {
            damage_taken_counters(c, mods, d)?;
        }
    }
    let max = c.i32(hp, 0x1c, "hp+0x1c max hp")?;
    let left = cur.wrapping_sub(d);
    let new = if left > 0 { left.min(max) } else { 0 };
    c.set_hp_i32(hp, HP, new, "hp+0x20 hp")?;
    if (cur + 99) / 100 - (new + 99) / 100 > 0 {
        c.set_i32(hp, TICKS_SINCE_HIT, 0, "hp+0x2c ticks since hit")?;
    }
    if d >= 1 {
        let taken = c.hp_i32(hp, DAMAGE_TAKEN, "hp+0x100 damage taken")?.wrapping_add(d);
        c.set_hp_i32(hp, DAMAGE_TAKEN, taken, "hp+0x100 damage taken")?;
        let n = c.hp_i32(hp, HITS_TAKEN, "hp+0x110 hits taken")?.wrapping_add(1);
        c.set_hp_i32(hp, HITS_TAKEN, n, "hp+0x110 hits taken")?;
        if ch != 0 {
            spawn_on_damage(c, hp, ch)?;
        } else if ty == 0 {
            building_spawn(c, hp, owner)?;
        }
        listeners(c, hp, src)?;
    }
    if cur >= 1 && c.hp_i32(hp, HP, "hp+0x20 hp")? == 0 {
        if c.i32(hp, 0x98, "hp+0x98 extra life")? < 1 {
            // A lethal hit is still credited to the attacker.
            c.death(hp)?;
        } else {
            c.set_hp_i32(hp, 0x9c, 0, "hp+0x9c")?;
            c.set_hp_i32(hp, HP, 1, "hp+0x20 hp (extra life)")?;
            c.hp_write(hp, REVIVED, 1, 1, "hp+0x31 revived")?;
        }
    }
    if src != 0 { dealt(c, src, owner, d) } else { Ok(()) }
}

/// Adds to the attacker's damage dealt, and makes an attacker that uses health to heal pay for a heal.
fn dealt(c: &mut impl HitCalls, src: Ptr, victim: Ptr, d: i32) -> R<()> {
    let ty = c.get_type(src)?;
    if ty != 0 && ty != 1 {
        return Ok(());
    }
    if ty == 1 && src != victim && d > 0 {
        let v = c.i32(src, 0x1d8, "char+0x1d8 damage dealt")?.wrapping_add(d);
        c.set_i32(src, 0x1d8, v, "char+0x1d8 damage dealt")?;
    }
    if d >= 0 || (ty == 0 && src == victim) {
        return Ok(());
    }
    let cb = combat_getter(c, src)?;
    let hp = hitpoint_getter(c, src)?;
    if cb == 0 || hp == 0 {
        return Ok(());
    }
    let data = c.ptr(cb, 0x18, "combat+0x18 data")?;
    if c.u8(data, 0x25e, "data+0x25e UseHealthToHeal")? == 0 {
        return Ok(());
    }
    let pct = c.i32(data, 0x264, "data+0x264 UseHealthToHealPercentModifier")?;
    let gid = c.i32(src, 0x30, "obj+0x30 gid")?;
    let cost = if ty == 1 { pct.wrapping_mul(d) } else { pct.wrapping_mul(d).wrapping_neg() / 100 };
    hit(c, hp, cost, gid, src)
}

fn listeners(c: &mut impl HitCalls, hp: Ptr, src: Ptr) -> R<()> {
    let list = c.ptr(hp, 0x130, "hp+0x130 listeners")?;
    if src == 0 || list == 0 || c.get_type(src)? != 1 {
        return Ok(());
    }
    for combat in c.ptr_list(list, 0, 0xc, "hp listeners")? {
        alert(c, combat, src)?;
    }
    Ok(())
}

/// Healing is blocked during the heal block countdown or when the unit's data forbids it.
pub fn heal_blocked(c: &mut impl HitCalls, hp: Ptr) -> R<bool> {
    if c.hp_i32(hp, 0x118, "hp+0x118 heal block")? > 0 {
        return Ok(true);
    }
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    let cb = if owner != 0 { combat_getter(c, owner)? } else { 0 };
    let data = if cb != 0 { c.ptr(cb, 0x18, "combat+0x18 data")? } else { 0 };
    Ok(data != 0 && c.u8(data, 0x248, "data+0x248 no heal")? != 0)
}

/// The attacker's `SelfDamagePerHit`, skipped while reviving or in an extra life.
pub fn self_hit(c: &mut impl HitCalls, owner: Ptr, dmg: i32) -> R<()> {
    let hp = hitpoint_getter(c, owner)?;
    if hp == 0 || c.hp_i32(hp, HP, "hp+0x20 hp")? < 1 || c.hp_read(hp, REVIVED, 1, "hp+0x31 revived")? != 0
        || c.i32(hp, 0x98, "hp+0x98 extra life")? >= 1 {
        return Ok(());
    }
    hit(c, hp, dmg, 0, owner)
}
