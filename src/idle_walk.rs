//! Defending units without a target wander to random passable points outside damaging spells.
use super::mem::{Ptr, R, missing};
use super::object::{hitpoint_getter, hp_0_test};
use super::path_plan::{PlanCalls, path_walk};
use super::vt;
use crate::client_trig::sin1024;

/// The game's random generator: an xorshift step, then `|x| mod n`. No draw happens when `n` is below 1.
pub fn logic_rand(s: &mut u32, n: i32) -> i32 {
    if n < 1 {
        return 0;
    }
    let mut x = if *s == 0 { u32::MAX } else { *s };
    x ^= x << 13;
    x ^= ((x as i32) >> 17) as u32;
    x ^= x << 5;
    *s = x;
    ((x as i32).unsigned_abs() % n as u32) as i32
}

/// The seed a site gives the movement's LogicRandom when it is the first to use it.
#[derive(Clone, Copy, PartialEq)]
pub enum FirstUse {
    Idle,
    Waypoint,
}

/// The movement's random state, created on first use.
pub fn rng_state(c: &mut impl PlanCalls, mov: Ptr, first: FirstUse) -> R<u32> {
    if let Some(s) = c.move_rng(mov)? {
        return Ok(s);
    }
    if c.ptr(mov, 0x190, "mov+0x190 LogicRandom")? != 0 {
        return missing("MoveRng record of the movement at t");
    }
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let gid = c.i32(owner, 0x30, "obj+0x30 gid")?;
    if first == FirstUse::Waypoint {
        return Ok(gid as u32);
    }
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    Ok(gid.wrapping_add(c.frame_sub_step(level)?) as u32)
}

fn hp_term(c: &mut impl PlanCalls, hp: Ptr) -> R<i32> {
    Ok((c.i32(hp, 0x5c, "hp+0x5c")? << 6) / 10 + c.i32(hp, 0x60, "hp+0x60")?)
}

fn slowed(c: &mut impl PlanCalls, obj: Ptr) -> R<bool> {
    if c.ptr(obj, 0x108, "obj+0x108 status")? == 0 || c.slow(obj)? < 1 {
        return Ok(false);
    }
    let mov = c.ptr(obj, 0x58, "obj+0x58 movement")?;
    if mov != 0 && c.u8(obj, 0x34, "obj+0x34 component bits")? >> 4 & 1 != 0 {
        return Ok(c.u8(mov, 0x19c, "mov+0x19c")? == 0);
    }
    Ok(true)
}

/// Returns true when the idle walk ran and the path is kept.
pub fn idle_gate(c: &mut impl PlanCalls, mov: Ptr, owner: Ptr) -> R<bool> {
    if c.global_u8(0x3ca)? == 0 {
        return Ok(false);
    }
    let hp = hitpoint_getter(c, owner)?;
    if hp == 0 || !hp_0_test(c, owner)? || hp_term(c, hp)? < 1 || c.i32(hp, 0x14, "hp+0x14 team")? != 1
        || slowed(c, owner)? {
        return Ok(false);
    }
    idle_point(c, mov, owner, hp)?;
    Ok(true)
}

fn idle_point(c: &mut impl PlanCalls, mov: Ptr, owner: Ptr, hp: Ptr) -> R<()> {
    if c.i32(mov, 0x9c, "mov+0x9c path count")? != 0 || hp_term(c, hp)? < 1 {
        return Ok(());
    }
    let mut s = rng_state(c, mov, FirstUse::Idle)?;
    let (x0, y0) = (vt::x(c, owner)?, vt::y(c, owner)?);
    for i in 0..25 {
        let r = logic_rand(&mut s, i << 8);
        let a = logic_rand(&mut s, 360) as u32;
        let px = x0.wrapping_add((sin1024(a) as i32).wrapping_mul(r) >> 10);
        let py = y0.wrapping_add((sin1024(a + 90) as i32).wrapping_mul(r) >> 10);
        if c.passable(mov, px >> 8, py >> 8)? && !in_damaging_spell(c, px, py)? {
            c.set_move_rng(mov, s)?;
            return path_walk(c, mov, (px, py), false);
        }
    }
    c.set_move_rng(mov, s)
}

/// A spell whose Radius holds (x, y) (unsigned d² < r²) with SpellData +0x2d0 [0] ≥ 1.
fn in_damaging_spell(c: &mut impl PlanCalls, x: i32, y: i32) -> R<bool> {
    for s in c.spells()? {
        let level = c.i32(s, 0x130, "spell+0x130 level")?;
        let r = c.spell_level_word(s, 0x170, level, "SpellData+0x170 Radius")?;
        let dx = x.wrapping_sub(c.i32(s, 0x20, "spell+0x20 x")?);
        let dy = y.wrapping_sub(c.i32(s, 0x24, "spell+0x24 y")?);
        if (dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32) < (r.wrapping_mul(r) as u32)
            && c.spell_level_word(s, 0x2d0, 0, "SpellData+0x2d0 [0]")? >= 1 {
            return Ok(true);
        }
    }
    Ok(false)
}
