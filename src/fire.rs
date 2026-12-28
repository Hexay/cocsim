//! What firing an attack changes on the attacker: hit counters, aim, kill delay, ammo and pushback.
use super::ability::{damage_radius, immunity_check, self_damage_per_hit};
use super::ability_projectile::activation_projectile;
use super::attack_volley::{ammo_count, burst, mods_of};
use super::chain::chain_distance;
use super::fire_aim::{AIM, Projectile, projectile_pick, shot_aim, zone_aim};
use super::mem::{Mem, Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, movement_getter};
use super::step::{KILL_COOL, PENDING, TARGET, set_u8};
use super::tick_calls::TickCalls;
use super::vt::{x, y};
use crate::client_trig::sin1024;

const SHOTS: u64 = 0x110;
const HITS: u64 = 0x114;
const AMMO: u64 = 0x9c;
const RELOAD: u64 = 0x268;
const MODE: u64 = 0x98;

fn overridden<C: TickCalls>(c: &mut C, combat: Ptr, prop: i32, what: &str, read: impl FnOnce(&mut C) -> R<i32>) -> R<i32> {
    let mods = mods_of(c, combat)?;
    if mods != 0 && immunity_check(c, mods, prop)? {
        return missing(format!("unsupported {what} override (property={prop:#x})"));
    }
    read(c)
}

/// Returns the `IncreasingDamage` stage 0, 1 or 2 from the hits on the current target. Always 0 with multiple targets.
fn damage_stage(c: &mut impl TickCalls, combat: Ptr, alt: bool) -> R<i32> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let n = if c.u8(combat, 0x295, "combat+0x295")? != 0 {
        c.i32(combat, 0x20, "combat+0x20")?
    } else if c.get_type(owner)? == 1 {
        let own = combat_getter(c, owner)?;
        c.i32(own, SHOTS, "combat+0x110 shots")?
    } else {
        0
    };
    let mods = mods_of(c, combat)?;
    let inc = if mods != 0 && immunity_check(c, mods, 0x13)? { c.reset_override(mods)? } else { c.u8(data, 0xd0, "data+0xd0 IncreasingDamage")? != 0 };
    if !inc || multi_target(c, combat, alt)? {
        return Ok(0);
    }
    let lv2 = c.i32(data, 0x110, "data+0x110 Lv2SwitchTime")?;
    let lv3 = c.i32(data, 0x114, "data+0x114 Lv3SwitchTime")?;
    Ok(if lv3 <= n { 2 } else { (lv2 <= n) as i32 })
}

/// An ability can override `MultiTargets`.
fn multi_target(c: &mut impl TickCalls, combat: Ptr, alt: bool) -> R<bool> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let v = overridden(c, combat, 0x65, "no MultiTargets word", |c| c.u8(data, if alt { 0xd9 } else { 0xd3 }, "data MultiTargets").map(i32::from))?;
    Ok(v != 0)
}

pub fn fire(c: &mut impl TickCalls, combat: Ptr, slot: u32, new_target: bool, alt: bool) -> R<()> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if c.u8(combat, 0x2a1, "combat+0x2a1 drop armed")? != 0 {
        set_u8(c, combat, 0x2a1, 0, "+0x2a1")?;
        set_u8(c, combat, PENDING, 1, "+0x297 pending loss")?;
        let v = c.global_i32(0x664)?;
        c.set_i32(combat, 0x2a8, v, "+0x2a8")?;
    }
    if new_target {
        c.set_i32(combat, HITS, 0, "+0x114 hits on target")?;
    }
    if ammo_count(c, combat, data)? > 0 && c.i32(combat, AMMO, "combat+0x9c ammo")? < 1 {
        return Ok(());
    }
    let mut t = c.ptr(combat + 8 * slot as u64, TARGET, "slot target")?;
    if c.u8(data, 0xdd, "data+0xdd TargetGroups")? != 0 {
        let mov = movement_getter(c, owner)?;
        if mov == 0 || c.i32(mov, 0xa0, "mov+0xa0 base speed")? < 1 {
            let g = c.ptr(combat, 0x338, "combat+0x338 group target")?;
            t = if g != 0 { g } else { t };
        }
    }
    let mode = damage_stage(c, combat, alt)?;
    if mode != c.i32(combat, MODE, "combat+0x98 mode")? {
        c.set_i32(combat, MODE, mode, "+0x98 mode")?;
    }
    if c.duel_able_foe_test(combat, t)? {
        return c.merge(combat, t);
    }
    if c.u8(combat, 0x296, "combat+0x296")? != 0 && projectile_pick(c, combat, 0, alt)?.is_none() {
        return count_shot(c, combat);
    }
    match projectile_pick(c, combat, t, alt)? {
        None => melee(c, combat, slot, t, alt)?,
        Some(p) => {
            let p = activation_projectile(c, owner, p)?;
            let (n, step) = burst(c, combat, alt)?;
            let shots = if n < 1 || step != 0 { 1 } else { n };
            for k in 0..shots {
                let drawn = shot_aim(c, combat, t, p, k)?;
                c.shot(combat, t, Projectile { drawn, ..p }, k, shots)?;
            }
        }
    }
    tail(c, combat, slot, t, alt)
}

fn count_shot(c: &mut impl Mem, combat: Ptr) -> R<()> {
    let s = c.i32(combat, SHOTS, "combat+0x110 shots")?.wrapping_add(1);
    c.set_i32(combat, SHOTS, s, "+0x110 shots")?;
    let h = c.i32(combat, HITS, "combat+0x114 hits on target")?.wrapping_add(1);
    c.set_i32(combat, HITS, h, "+0x114 hits on target")
}

/// An attack without a projectile. Healers skip targets at full health.
fn melee(c: &mut impl TickCalls, combat: Ptr, slot: u32, t: Ptr, alt: bool) -> R<()> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if t != 0 && c.damage_0(combat)? < 0 {
        let hp = hitpoint_getter(c, t)?;
        if hp == 0 {
            return Ok(());
        }
        if c.heal_blocked(hp)? || c.i32(hp, 0x20, "hitpoint+0x20 hp")? == c.i32(hp, 0x1c, "hitpoint+0x1c max hp")? {
            return Ok(());
        }
    }
    if t != 0 && c.get_type(owner)? == 0 {
        // Inside a zone, damage is scaled by the zone's percentage.
        if zone_aim(c, combat, t)? != 100 {
            return missing("unsupported zone damage percent");
        }
    }
    let mods = mods_of(c, combat)?;
    let radius = damage_radius(c, mods, data)?;
    if radius >= 1 {
        return c.area_strike(combat, t);
    }
    if t == 0 {
        return Ok(());
    }
    let chain = chain_distance(c, combat)? > 0;
    c.strike(combat, t)?;
    let s = combat + 4 * slot as u64;
    if multi_target(c, combat, alt)? {
        let hp = hitpoint_getter(c, t)?;
        if hp != 0 && c.i32(hp, 0x20, "hitpoint+0x20 hp")? == 0 {
            let d = c.i32(data, 0x118, "data+0x118 AlternatePickNewTargetDelay")?;
            c.set_i32(s, KILL_COOL, d, "+0x1f8 kill delay (AlternatePickNewTargetDelay)")?;
        }
    }
    let mods = mods_of(c, combat)?;
    let kc = if mods != 0 && immunity_check(c, mods, 0x60)? { c.kill_cooldown_override(mods)? } else { c.i32(data, 0x268, "data+0x268 TargetKilledCooldownTimer")? };
    if kc >= 1 {
        c.set_i32(s, KILL_COOL, kc, "+0x1f8 kill delay")?;
    }
    if chain { c.chain_hit(combat, t) } else { Ok(()) }
}

fn tail(c: &mut impl TickCalls, combat: Ptr, slot: u32, t: Ptr, alt: bool) -> R<()> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let s = combat + 4 * slot as u64;
    if t != 0 && c.i32(data, 0x138, "data+0x138 Damage2")? != 0 {
        let at = if projectile_pick(c, combat, 0, alt)?.is_none() { t } else { owner };
        let d = c.i32(data, 0x140, "data+0x140 Damage2Delay")?;
        c.set_i32(s, 0x3f0, d, "+0x3f0 Damage2 wait")?;
        let (px, py) = (x(c, at)?, y(c, at)?);
        c.set_i32(s, 0x418, px, "+0x418 Damage2 x")?;
        c.set_i32(s, 0x440, py, "+0x440 Damage2 y")?;
    }
    if ammo_count(c, combat, data)? > 0 && c.i32(combat, RELOAD, "combat+0x268 reload")? < 1 {
        let a = c.i32(combat, AMMO, "combat+0x9c ammo")?.wrapping_sub(1);
        let r = c.i32(combat, 0x264, "combat+0x264 reload time")?;
        c.set_i32(combat, RELOAD, r, "+0x268 reload")?;
        c.set_i32(combat, AMMO, a, "+0x9c ammo")?;
    }
    if t != 0 && c.get_type(owner)? == 1 {
        pushback_aim(c, combat, owner)?;
    }
    if t != 0 {
        let tc = combat_getter(c, t)?;
        if tc != 0 {
            c.alliance_alert(tc, owner)?;
        }
    }
    let mods = mods_of(c, combat)?;
    if mods != 0 {
        let d = self_damage_per_hit(c, mods)?;
        if d != 0 {
            c.self_hit(owner, d)?;
        }
    }
    count_shot(c, combat)?;
    let retarget = if mods != 0 && immunity_check(c, mods, 0x41)? {
        return missing("unsupported RetargetAfterHit override");
    } else {
        c.u8(data, 0x25c, "data+0x25c RetargetAfterHit")? != 0
    };
    if retarget { c.forced_drop(combat) } else { Ok(()) }
}

/// Aims the self pushback opposite to the unit's heading.
fn pushback_aim(c: &mut impl Mem, combat: Ptr, owner: Ptr) -> R<()> {
    let def = c.ptr(owner, 0x18, "obj+0x18 data")?;
    let p = c.def_word(def, 0x284, "CharacterData+0x284 PushbackAfterHit")? as i32;
    if p < 1 {
        return Ok(());
    }
    let mov = movement_getter(c, owner)?;
    if mov == 0 {
        return Ok(());
    }
    let h = c.i32(mov, 0x6c, "mov+0x6c heading")?;
    let ax = p.wrapping_mul(sin1024((h + 90).rem_euclid(360) as u32) as i32).wrapping_neg() / 1024;
    let ay = p.wrapping_mul(sin1024(h.rem_euclid(360) as u32) as i32).wrapping_neg() / 1024;
    c.set_i32(combat, AIM, ax, "+0xa8 aim x (pushback)")?;
    c.set_i32(combat, AIM + 4, ay, "+0xac aim y (pushback)")
}
