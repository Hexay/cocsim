//! Drops group members that died, became disabled or cloaked, left range, went underground or are dashing.
use super::find_target::smart_healer_gate;
use super::group::friendly_groups;
use super::mem::{Ptr, R};
use super::object::{hp_0_test, modifier_lookup};
use super::range::in_range;
use super::step::TARGET;
use super::target_groups::moves;
use super::target_tests::{cloaked, dashing, disabled, is_wall, sees_cloaked};
use super::tick_calls::TickCalls;

fn leaves(c: &mut impl TickCalls, combat: Ptr, owner: Ptr, m: Ptr) -> R<bool> {
    if !hp_0_test(c, m)? || disabled(c, m)? {
        return Ok(true);
    }
    if !smart_healer_gate(c, combat)? && !friendly_groups(c, combat, owner)? {
        let mods = modifier_lookup(c, owner)?;
        if (mods == 0 || !sees_cloaked(c, mods)?) && cloaked(c, m)? {
            return Ok(true);
        }
    }
    if !moves(c, owner)? && !in_range(c, combat, m, 100)? {
        return Ok(true);
    }
    if c.get_type(m)? == 1 && c.u8(m, 0x194, "char+0x194")? != 0 && c.u8(m, 0x195, "char+0x195")? == 0 {
        return Ok(true);
    }
    dashing(c, m)
}

pub fn group_prune(c: &mut impl TickCalls, combat: Ptr) -> R<()> {
    let n0 = c.i32(combat, 0x38c, "combat+0x38c group count")?;
    if n0 < 1 {
        return Ok(());
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let (mut i, mut n) = (0i32, n0);
    while i < n {
        let list = c.ptr(combat, 0x380, "combat+0x380 group members")?;
        let m = c.ptr(list, 8 * i as u64, "group member")?;
        if !leaves(c, combat, owner, m)? {
            i += 1;
            continue;
        }
        n -= 1;
        c.set_i32(combat, 0x38c, n, "+0x38c group count")?;
        for j in i..n {
            let v = c.read(list + 8 * (j as u64 + 1), 8, "group member")?;
            c.write(list + 8 * j as u64, 8, v, "group member")?;
        }
        if c.ptr(combat, 0x338, "combat+0x338 group pick")? == m {
            c.write(combat + 0x338, 8, 0, "+0x338 group pick")?;
        }
    }
    if n == 0 && friendly_groups(c, combat, owner)? {
        let t = c.ptr(combat, TARGET, "combat+0x28 target")?;
        if t != 0 && is_wall(c, t)? {
            c.forced_drop(combat)?;
        }
    }
    Ok(())
}
