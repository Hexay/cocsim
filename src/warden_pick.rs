//! The Grand Warden's pick: a weighted vote over the targets of the group members, with a wait for the group to
//! retarget and a second vote when walls win.
use super::group::weight;
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter, hp_0_test};
use super::range::{attack_range, in_range, level_index};
use super::step::kill_switch;
use super::step::set_target;
use super::target_groups::warden_refresh;
use super::target_tests::is_wall;
use super::tick_calls::TickCalls;
use super::vt::dist2;

const DROP_ARMED: u64 = 0x2a1;

#[derive(Default)]
struct Vote {
    objs: Vec<Ptr>,
    weights: Vec<i32>,
    best: i32,
    winner: Ptr,
}

impl Vote {
    /// A strictly heavier tally takes the lead.
    fn cast(&mut self, t: Ptr, w: i32) {
        let v = match self.objs.iter().position(|&o| o == t) {
            Some(i) => {
                self.weights[i] = self.weights[i].wrapping_add(w);
                self.weights[i]
            }
            None => {
                self.objs.push(t);
                self.weights.push(w);
                w
            }
        };
        if v > self.best {
            self.winner = t;
        }
        self.best = self.best.max(v);
    }
}

fn team(c: &mut impl TickCalls, o: Ptr) -> R<i32> {
    let hp = hitpoint_getter(c, o)?;
    c.i32(hp, 0x14, "hp+0x14 team")
}

/// The winner, or the wait (WARDEN_WAITS_FOR_GROUP_RETARGETING: enough group weight, too little of it on targets).
fn take(c: &mut impl TickCalls, combat: Ptr, slot: u32, t: Ptr, total: i32, targeted: i32) -> R<bool> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if c.global_u8(0x5a5)? != 0 {
        let min = c.i32(data, 0x1c0, "data+0x1c0 TargetGroupsMinWeight")?;
        if min <= total && targeted < min {
            if in_range(c, combat, t, 100)? {
                set_target::set_target(c, combat, t, slot)?;
                c.write(combat + DROP_ARMED, 1, 1, "+0x2a1 drop armed")?;
            }
            return Ok(true);
        }
    }
    set_target::set_target(c, combat, t, slot)?;
    Ok(true)
}

/// Returns whether the pick is made.
pub fn warden_pick(c: &mut impl TickCalls, combat: Ptr, slot: u32, old: Ptr) -> R<bool> {
    warden_refresh(c, combat)?;
    c.set_i32(combat, 0x3ac, 0, "+0x3ac vote count")?;
    c.set_i32(combat, 0x3bc, 0, "+0x3bc vote count")?;
    c.write(combat + DROP_ARMED, 1, 0, "+0x2a1 drop armed")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let idx = level_index(c, level)?;
    let r = attack_range(c, combat, Some(idx), false)?;
    let members = c.ptr_list(combat, 0x380, 0x38c, "combat+0x380 group members")?;
    let own_team = team(c, owner)?;
    let (mut vote, mut walls, mut total, mut targeted) = (Vote::default(), false, 0i32, 0i32);
    for &m in &members {
        let w = weight(c, combat, owner, m)?;
        if c.get_type(m)? == 1 {
            total = total.wrapping_add(w);
        }
        let mc = combat_getter(c, m)?;
        let mut t = if mc != 0 { c.ptr(mc, 0x28, "combat+0x28 target")? } else { 0 };
        if t == 0 || team(c, t)? == own_team {
            continue;
        }
        let wall = is_wall(c, t)?;
        walls |= wall;
        targeted = targeted.wrapping_add(w);
        if wall {
            let goal = c.ptr(mc, 0x78, "combat+0x78 goal")?;
            if goal == 0 {
                continue;
            }
            let near = r.wrapping_sub(0x200).wrapping_mul(r.wrapping_sub(0x200));
            if dist2(c, goal, t)? > near && dist2(c, goal, owner)? > r.wrapping_mul(r) {
                continue;
            }
            t = goal;
        }
        vote.cast(t, w);
    }
    if vote.winner == 0 && walls {
        for &m in &members {
            let w = weight(c, combat, owner, m)?;
            let mc = combat_getter(c, m)?;
            let t = if mc != 0 { c.ptr(mc, 0x28, "combat+0x28 target")? } else { 0 };
            if t != 0 {
                vote.cast(t, w);
            }
        }
    }
    c.set_i32(combat, 0x3ac, vote.objs.len() as i32, "+0x3ac vote count")?;
    c.set_i32(combat, 0x3bc, vote.weights.len() as i32, "+0x3bc vote count")?;
    if vote.winner != 0 {
        return take(c, combat, slot, vote.winner, total, targeted);
    }
    let interval = kill_switch(c, 0x5c)?;
    if interval > 0 && members.is_empty() {
        let v = c.i32(combat, 0x328, "combat+0x328 Warden refresh")?.min(interval);
        c.set_i32(combat, 0x328, v, "+0x328 Warden refresh")?;
    }
    if old == 0 || c.i32(combat, 0x23c, "combat+0x23c alert")? > 0 {
        return Ok(false);
    }
    if !hp_0_test(c, old)? || !in_range(c, combat, old, 100)? || (!walls && is_wall(c, old)?) {
        return Ok(false);
    }
    set_target::set_target(c, combat, old, slot)?;
    Ok(true)
}
