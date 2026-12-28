//! The movement logic tick: clearing paths without a target, the repath countdown and the stuck counter.
use super::follow_leg::follow_leg;
use super::idle_walk::idle_gate;
use super::mem::{Ptr, R, missing};
use super::mover::clear_path;
use super::ability::immunity_check;
use super::bucket::BucketCalls;
use super::order_pick::order_pick;
use super::override_end::override_end;
use super::object::{combat_getter, hitpoint_getter, hp_0_test, modifier_lookup};
use super::path_plan::PlanCalls;
use super::range::in_range;
use super::step::is_siege;
use super::stuck_rescue::stuck_count;

pub fn movement_tick(c: &mut (impl PlanCalls + BucketCalls), mov: Ptr) -> R<()> {
    let count = c.i32(mov, 0x9c, "mov+0x9c path count")?;
    if c.u8(mov, 0x1a3, "mov+0x1a3 override walk")? != 0 {
        if count != 0 {
            return Ok(());
        }
        c.write(mov + 0x1a3, 1, 0, "mov+0x1a3 override walk")?;
        let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
        let combat = combat_getter(c, owner)?;
        override_end(c, combat, 0, 200)?;
    }
    if c.ptr(mov, 0x170, "mov+0x170 order source")? != 0 {
        order(c, mov)?;
    }
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let combat = combat_getter(c, owner)?;
    if combat == 0 {
        return missing("movement without a combat component");
    }
    if c.u8(combat, 0x2a2, "combat+0x2a2 group member")? == 0 {
        let order = c.ptr(mov, 0x178, "mov+0x178 explicit order")?;
        let t = if order != 0 { order } else { c.ptr(combat, 0x28, "combat+0x28 target")? };
        if t == 0 && c.u8(mov, 0x19c, "mov+0x19c on blocked")? == 0 && c.u8(mov, 0x19d, "mov+0x19d follower")? == 0
            && c.i32(combat, 0x278, "combat+0x278")? < 1 && c.ptr(combat, 0x4a0, "combat+0x4a0")? == 0 {
            if !idle_gate(c, mov, owner)? {
                c.write(mov + 0x19b, 1, 0, "mov+0x19b chasing")?;
                clear_path(c, mov)?;
            }
        }
    }
    let delay = c.i32(mov, 0x150, "mov+0x150 repath delay")?;
    if c.u8(mov, 0x19b, "mov+0x19b chasing")? != 0 && delay > 0 {
        if c.u8(mov, 0x19c, "mov+0x19c on blocked")? == 0 {
            let d = delay.max(0x40) - 0x40;
            c.set_i32(mov, 0x150, d, "mov+0x150 repath delay")?;
            if d == 0 {
                c.replan(mov)?;
            }
        } else {
            c.set_i32(mov, 0x150, delay.max(0x41) - 0x40, "mov+0x150 repath delay")?;
        }
    }
    stuck_count(c, mov)?;
    follow_leg(c, mov)
}

/// An order stays active while its path runs. Once the path ends, or a non-siege unit's target dies, an order within
/// range completes and is cleared before a re-plan.
fn order(c: &mut (impl PlanCalls + BucketCalls), mov: Ptr) -> R<()> {
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let siege = is_siege(c, owner)?;
    let t = c.ptr(mov, 0x178, "mov+0x178 explicit order")?;
    if t == 0 {
        return order_pick(c, mov, siege);
    }
    let dead = !siege && !hp_0_test(c, t)?;
    if !dead && c.i32(mov, 0x9c, "mov+0x9c path count")? != 0 {
        return c.write(mov + 0x1a0, 1, 1, "mov+0x1a0 order active");
    }
    let combat = combat_getter(c, owner)?;
    if c.u8(mov, 0x1a0, "mov+0x1a0 order active")? == 0 && !dead {
        if re_plan_test(c, combat, siege)? {
            c.replan(mov)?;
        }
        return Ok(());
    }
    if dead || in_range(c, combat, t, 100)? {
        if siege && c.global_u8(0x50c)? != 0 {
            let hp = hitpoint_getter(c, owner)?;
            if hp != 0 {
                c.siege_crash(hp)?;
            }
        } else {
            c.write(mov + 0x1a1, 1, 0, "mov+0x1a1 straight")?;
            c.write(mov + 0x170, 8, 0, "mov+0x170 order source")?;
            c.write(mov + 0x178, 8, 0, "mov+0x178 explicit order")?;
            c.replan(mov)?;
        }
    }
    c.write(mov + 0x1a0, 1, 0, "mov+0x1a0 order active")
}

/// Siege machines with a piercing projectile or a certain ability re-plan an idle order every step.
fn re_plan_test(c: &mut impl PlanCalls, combat: Ptr, siege: bool) -> R<bool> {
    if !siege {
        return Ok(false);
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x30)? {
        return Ok(true);
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(c.u8(data, 0xdc, "data+0xdc PenetratingProjectile")? != 0)
}
