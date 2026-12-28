//! The per tick update of hit points: regeneration, timed max HP, poison, extra life and lifetime decay.
use super::ability::{immunity_check, lose_hp_interval, lose_hp_per_tick};
use super::heal_stack;
use super::hit::{DAMAGE_TAKEN, HP, HitCalls, REVIVED, hit};
use super::hit_spawn::spawn_on_damage;
use super::hp_override::override_hp;
use super::mem::{Ptr, R, missing};
use super::object::{combat_getter, modifier_lookup};
use super::target_tests::dashing;

const MAX: u64 = 0x1c;
/// Poison: percent-ish strength +0x5c (fades −10 per tick once the timer ends), timer +0x60 (ms), damage +0x64.
const POISON: u64 = 0x5c;
const POISON_MS: u64 = 0x60;
const POISON_DMG: u64 = 0x64;
const EXTRA_LIFE: u64 = 0x98;
const REGEN_MS: u64 = 0x28;
const CHANGE: u64 = 0x34;
/// Decay per tick, fixed at the first tick that finds it < 1 (CharacterData +0x31c LoseHpPerTick, +0x320
/// LoseHpInterval, or the ability overrides).
const DECAY: u64 = 0x114;

pub fn hitpoint_tick(c: &mut impl HitCalls, hp: Ptr) -> R<()> {
    for off in [0x118, 0x120, 0x124] {
        let v = c.i32(hp, off, "hp countdown")?;
        if v > 0 {
            c.set_i32(hp, off, v - 1, "hp countdown")?;
        }
    }
    regen(c, hp)?;
    max_hp_change(c, hp)?;
    poison(c, hp)?;
    extra_life_end(c, hp)?;
    heal_stack::age(c, hp)?;
    let n = c.i32(hp, 0x2c, "hp+0x2c ticks since hit")?.wrapping_add(1);
    c.set_i32(hp, 0x2c, n, "hp+0x2c ticks since hit")?;
    let t = c.i32(hp, 0x10c, "hp+0x10c team timer")?;
    if t > 0 {
        let left = t.wrapping_sub(0x40);
        c.set_i32(hp, 0x10c, if t <= 0x40 { 0 } else { left }, "hp+0x10c team timer")?;
        if t <= 0x40 {
            let prev = c.i32(hp, 0x108, "hp+0x108 previous team")?;
            if prev != -1 && prev != c.i32(hp, 0x14, "hp+0x14 team word")? {
                return missing("unsupported team restore");
            }
        }
    }
    decay(c, hp)
}

/// Whether `hitpoint_tick` of a building's or trap's component would only count +0x2c up: no countdown, regen, max-HP
/// change, poison, extra life, heal slot, team timer or decay runs, and no ability could start one. `hp`: the
/// component, `hit`: where its hit words are read, `owner`: the object.
pub fn idle(hp: &[u8], hit: &[u8], owner: &[u8]) -> bool {
    let w = |b: &[u8], o: u64| b.get(o as usize..o as usize + 4).map_or(1, |b| i32::from_le_bytes(b.try_into().unwrap()));
    let stopped = [0x118, 0x120, 0x124, CHANGE, POISON_MS, POISON, EXTRA_LIFE, 0x10c, DECAY].iter().all(|&o| w(hp, o) < 1);
    let mods = owner.get(0xd0..0xd7).is_none_or(|p| p != [0; 7]) && owner[0x36] >> 3 & 1 != 0;
    stopped && !mods && (hp[0x30] == 0 || w(hit, HP) >= w(hp, MAX)) && heal_stack::empty(|o| w(hit, o))
}

/// Regenerates toward max HP at a rate per second per 1% of max. A rate below 1 restores at once.
fn regen(c: &mut impl HitCalls, hp: Ptr) -> R<()> {
    if c.u8(hp, 0x30, "hp+0x30 regen")? == 0 {
        return Ok(());
    }
    let max = c.i32(hp, MAX, "hp+0x1c max hp")?;
    let cur = c.hp_i32(hp, HP, "hp+0x20 hp")?;
    if cur >= max {
        return Ok(());
    }
    let rate = c.i32(hp, 0x24, "hp+0x24 regen rate")?;
    if rate < 1 {
        c.set_hp_i32(hp, HP, max, "hp+0x20 hp (regen)")?;
        return c.set_i32(hp, REGEN_MS, 0, "hp+0x28 regen ms");
    }
    let per = if max / 100 != 0 { rate.wrapping_mul(1000) / (max / 100) } else { 0 }.max(1);
    let ms = c.i32(hp, REGEN_MS, "hp+0x28 regen ms")?.wrapping_add(0x40);
    let q = ms / per;
    let new = cur.wrapping_add(q.wrapping_mul(100));
    if new >= max {
        c.set_hp_i32(hp, HP, max, "hp+0x20 hp (regen)")?;
        c.set_i32(hp, REGEN_MS, 0, "hp+0x28 regen ms")?;
        return missing("unsupported full regen (owner vt+0x1a8)");
    }
    c.set_hp_i32(hp, HP, new, "hp+0x20 hp (regen)")?;
    c.set_i32(hp, REGEN_MS, ms - q * per, "hp+0x28 regen ms")
}

/// When a timed max HP change ends, HP keeps its ratio to the restored maximum.
fn max_hp_change(c: &mut impl HitCalls, hp: Ptr) -> R<()> {
    let t = c.i32(hp, CHANGE, "hp+0x34 max-hp change timer")?;
    if t <= 0 {
        return Ok(());
    }
    c.set_i32(hp, CHANGE, t.wrapping_sub(0x40), "hp+0x34 max-hp change timer")?;
    if (t as u32) > 0x40 {
        return Ok(());
    }
    c.set_i32(hp, CHANGE, 0, "hp+0x34 max-hp change timer")?;
    let cur = c.hp_i32(hp, HP, "hp+0x20 hp")?;
    if cur <= 0 {
        return Ok(());
    }
    let mut base = c.i32(hp, 0x18, "hp+0x18 base max hp")?;
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x3e)? {
        base = override_hp(c, mods)?;
    }
    for off in (CHANGE..0x48).step_by(4) {
        c.set_i32(hp, off, 0, "hp+0x34..+0x44 max-hp change")?;
    }
    let max = c.i32(hp, MAX, "hp+0x1c max hp")? as i64;
    let permille = if max != 0 { (cur as i64 * 1000 / max) as i32 } else { 0 };
    let new = ((permille as i64 * base as i64) / 1000) as i32;
    c.set_i32(hp, MAX, base, "hp+0x1c max hp")?;
    c.set_hp_i32(hp, HP, new.max(1), "hp+0x20 hp (max-HP change)")
}

/// Poison damage for this tick, fading once its timer runs out.
fn poison(c: &mut impl HitCalls, hp: Ptr) -> R<()> {
    let ms = c.i32(hp, POISON_MS, "hp+0x60 poison timer")?;
    let strength = if ms < 1 {
        let s = c.i32(hp, POISON, "hp+0x5c poison")?;
        if s <= 0 {
            return Ok(());
        }
        let left = s.wrapping_sub(10);
        if s <= 9 || left == 0 {
            c.set_i32(hp, POISON, 0, "hp+0x5c poison")?;
            c.set_i32(hp, POISON_DMG, 0, "hp+0x64 poison damage")?;
            return Ok(());
        }
        c.set_i32(hp, POISON, left, "hp+0x5c poison")?;
        left
    } else {
        c.set_i32(hp, POISON_MS, ms.max(0x40) - 0x40, "hp+0x60 poison timer")?;
        let s = c.i32(hp, POISON, "hp+0x5c poison")?;
        if s <= 0 {
            return Ok(());
        }
        s
    };
    let x = c.i32(hp, POISON_DMG, "hp+0x64 poison damage")?.wrapping_mul(strength);
    hit(c, hp, (x / 1000).wrapping_mul(0x40) / 1000, 0, 0)
}

/// Character `owner` held: vt+0xa0 == 1, +0x194 set, +0x195 clear (the extra-life clock and the decay skip it).
fn held(c: &mut impl HitCalls, owner: Ptr) -> R<bool> {
    Ok(c.get_type(owner)? == 1 && c.u8(owner, 0x194, "char+0x194")? != 0 && c.u8(owner, 0x195, "char+0x195")? == 0)
}

/// Ends an extra life by killing the unit. A dashing unit is held at 1 HP for a limited time first.
fn extra_life_end(c: &mut impl HitCalls, hp: Ptr) -> R<()> {
    let life = c.i32(hp, EXTRA_LIFE, "hp+0x98 extra life")?;
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    if life < 1 || held(c, owner)? {
        return Ok(());
    }
    let left = life.wrapping_sub(0x40);
    c.set_i32(hp, EXTRA_LIFE, left, "hp+0x98 extra life")?;
    if left != 0 && !(life < 0x40 && c.hp_read(hp, REVIVED, 1, "hp+0x31 revived")? != 0) {
        return Ok(());
    }
    let hold = c.hp_i32(hp, 0x9c, "hp+0x9c")?;
    if dashing(c, owner)? && hold <= 9999 {
        c.set_i32(hp, EXTRA_LIFE, 1, "hp+0x98 extra life (held)")?;
        return c.set_hp_i32(hp, 0x9c, hold.wrapping_add(0x40), "hp+0x9c");
    }
    let combat = combat_getter(c, owner)?;
    if combat != 0 {
        c.write(combat + 0x27c, 1, 0, "combat+0x27c")?;
    }
    c.set_hp_i32(hp, HP, 0, "hp+0x20 hp (extra life end)")?;
    c.death(hp)?;
    c.hp_write(hp, REVIVED, 1, 0, "hp+0x31 revived")?;
    c.set_hp_i32(hp, 0x9c, 0, "hp+0x9c")
}

/// Lifetime decay turns HP into damage taken.
fn decay(c: &mut impl HitCalls, hp: Ptr) -> R<()> {
    let owner = c.ptr(hp, 8, "hp+0x8 owner")?;
    let mut per = c.i32(hp, DECAY, "hp+0x114 decay per tick")?;
    if per < 1 {
        let (mut amount, mut interval) = if c.get_type(owner)? == 1 {
            let def = c.ptr(owner, 0x18, "char+0x18 data")?;
            (c.def_word(def, 0x31c, "CharacterData+0x31c LoseHpPerTick")? as i32,
             c.def_word(def, 0x320, "CharacterData+0x320 LoseHpInterval")? as i32)
        } else {
            (0, 0)
        };
        let mods = modifier_lookup(c, owner)?;
        if mods != 0 {
            let a = lose_hp_per_tick(c, mods)?;
            let b = lose_hp_interval(c, mods)?;
            if a >= 1 {
                amount = a;
            }
            if b >= 1 {
                interval = b;
            }
        }
        if amount < 1 || interval < 1 {
            return Ok(());
        }
        let rate = amount.wrapping_mul(100_000) / interval;
        let max = c.i32(hp, MAX, "hp+0x1c max hp")? as i64;
        let ms = if rate != 0 { (max * 1000 / rate as i64) as i32 } else { 0 };
        let ticks = (ms / 64).max(1);
        per = c.hp_i32(hp, HP, "hp+0x20 hp")? / ticks;
        c.set_i32(hp, DECAY, per, "hp+0x114 decay per tick")?;
        if per < 1 {
            return Ok(());
        }
    }
    if held(c, owner)? {
        return Ok(());
    }
    let cur = c.hp_i32(hp, HP, "hp+0x20 hp")?;
    if cur > 0 {
        let d = cur.min(per);
        c.set_hp_i32(hp, HP, cur - d, "hp+0x20 hp (decay)")?;
        let taken = c.hp_i32(hp, DAMAGE_TAKEN, "hp+0x100 damage taken")?.wrapping_add(d);
        c.set_hp_i32(hp, DAMAGE_TAKEN, taken, "hp+0x100 damage taken (decay)")?;
        if c.get_type(owner)? == 1 {
            spawn_on_damage(c, hp, owner)?;
        }
        if cur - d != 0 {
            return Ok(());
        }
        return c.death(hp);
    }
    c.set_i32(hp, DECAY, 0, "hp+0x114 decay per tick")
}
