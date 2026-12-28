//! What a unit does when a hit is reflected: the Spiky Tower's spike, which takes a share of the attacker's max HP, or
//! a plain counter hit.
use super::ability::fixed_targeting;
use super::ability_arrow::ArrowCalls;
use super::alliance_alert::attack_time;
use super::attack_volley::burst;
use super::fire_aim::projectile_pick;
use super::hit::hit;
use super::mem::{Ptr, R, missing};
use super::object::{hitpoint_getter, modifier_lookup};
use super::range::{in_range, level_index};
use super::shot::pdata;
use super::shot_object::{aim_track, construct, launch};
use super::target_tests::layer_test;
use super::tick_calls::TickCalls;
use super::vt::{x, y};

const TARGET: u64 = 0x28;
const WIND: u64 = 0x118;
const SHOTS: u64 = 0x110;

pub fn answer<C: TickCalls + ArrowCalls>(c: &mut C, combat: Ptr, src: Ptr, dmg: i32) -> R<()> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let permil = c.i32(data, 0x250, "data+0x250 SpikeDamagePermilHp")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let bit = 1u32 << (level_index(c, level)? & 31);
    let alt = c.i32(combat, 0x2ac, "combat+0x2ac alt bits")? as u32 & bit != 0;
    if permil < 1 { counter(c, combat, owner, src, alt) } else { spike(c, combat, owner, src, dmg, permil, alt) }
}

/// The wind-up a counter hit needs: the burst length with fixed targeting, else the attack time.
fn full_wind<C: TickCalls>(c: &mut C, combat: Ptr, owner: Ptr) -> R<i32> {
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && fixed_targeting(c, mods)? {
        let (n, step) = burst(c, combat, false)?;
        if n > 0 {
            return Ok(step.wrapping_mul(n));
        }
    }
    attack_time(c, owner)
}

fn counter<C: TickCalls>(c: &mut C, combat: Ptr, owner: Ptr, src: Ptr, alt: bool) -> R<()> {
    let wind = c.i32(combat, WIND, "combat+0x118 wind")?;
    if full_wind(c, combat, owner)? > wind || !layer_test(c, combat, src)? || !in_range(c, combat, src, 100)? {
        return Ok(());
    }
    c.write(combat + TARGET, 8, src, "no +0x28 target word (counter hit)")?;
    c.fire(combat, 0, true, alt)?;
    c.write(combat + TARGET, 8, 0, "no +0x28 target word (counter hit)")?;
    c.set_i32(combat, WIND, 0, "no +0x118 wind word (counter hit)")
}

fn spike<C: TickCalls + ArrowCalls>(c: &mut C, combat: Ptr, owner: Ptr, src: Ptr, dmg: i32, permil: i32, alt: bool) -> R<()> {
    if dmg < 1 || c.get_type(src)? != 1 {
        return Ok(());
    }
    let hp = hitpoint_getter(c, src)?;
    if hp == 0 || c.u8(combat, 0x27e, "combat+0x27e active")? == 0
        || c.i32(combat, 0x478, "combat+0x478 activation delay")? >= 1 {
        return Ok(());
    }
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let state = c.ptr(level, 0x58, "level+0x58 state")?;
    if c.ptr(state, 0x88, "level state+0x88")? != 0 {
        return missing("unsupported level damage modifier");
    }
    let back = permil.wrapping_mul(c.i32(hp, 0x1c, "hitpoint+0x1c max hp")?) / 1000;
    if back < 1 {
        return Ok(());
    }
    let Some(p) = projectile_pick(c, combat, 0, alt)? else {
        let gid = c.i32(owner, 0x30, "obj+0x30 gid")?;
        return hit(c, hp, back, gid, owner);
    };
    let pd = pdata(c, &p)?;
    let s = (x(c, owner)?, y(c, owner)?);
    let shots = c.i32(combat, SHOTS, "combat+0x110 shots")?;
    let ohp = hitpoint_getter(c, owner)?;
    let mut pr = construct(c, &pd, owner)?;
    launch(c, &mut pr, &pd, owner, s.0, s.1)?;
    aim_track(c, &mut pr, &pd, s, shots, src)?;
    pr.set_i32(0x198, back);
    pr.set_i32(0x1c8, c.i32(ohp, 0x14, "hp+0x14 team")?);
    pr.set_u8(0x284, 0);
    c.add_projectile(pr);
    c.set_i32(combat, SHOTS, shots.wrapping_add(1), "no +0x110 shots word (spike)")
}
