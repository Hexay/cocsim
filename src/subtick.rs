//! The every-sub-step part of combat: the activation delay, the wind-up, target groups and turret angle.
use super::ability::{fight_with_groups, immunity_check, reflect_behavior, reflects_damage_flag};
use super::combat_tick::dt_gate;
use super::mem::{R, Ptr};
use super::object::{hitpoint_getter, modifier_lookup};
use super::group::group_tick;
use super::tick_calls::TickCalls;

pub fn subtick(c: &mut impl TickCalls, combat: Ptr) -> R<()> {
    if c.u8(combat, 0x27e, "combat+0x27e active")? == 0 {
        return Ok(());
    }
    let delay = c.i32(combat, 0x478, "combat+0x478 activation delay")?;
    if delay >= 1 {
        return c.set_i32(combat, 0x478, delay - 0x10, "+0x478 activation delay");
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let mods = modifier_lookup(c, owner)?;
    if reflects_damage_flag(c, mods, data)?
        && !(mods != 0 && immunity_check(c, mods, 0x1a)? && reflect_behavior(c, mods)? == 1) {
        let dt = dt_gate(c, owner, 0x10)?;
        let a = c.i32(combat, 0x3e8, "combat+0x3e8 boost")? + 100;
        let b = c.i32(combat, 0x3e0, "combat+0x3e0 boost")? + 100;
        let w = c.i32(combat, 0x118, "combat+0x118 wind")?;
        return c.set_i32(combat, 0x118, a.wrapping_mul(dt).wrapping_mul(b) / 10000 + w, "+0x118 wind (sub-tick)");
    }
    if c.u8(data, 0xdd, "data+0xdd TargetGroups")? | c.u8(combat, 0x2a2, "combat+0x2a2")? != 0 {
        return group_tick(c, combat);
    }
    let hp = hitpoint_getter(c, owner)?;
    if hp != 0 && c.i32(hp, 0x14, "hp+0x14 team")? == 1 {
        return Ok(());
    }
    let groups = if mods != 0 && immunity_check(c, mods, 0x26)? {
        fight_with_groups(c, mods)?
    } else {
        c.u8(combat, 0x2a4, "combat+0x2a4")? != 0
    };
    if groups { group_tick(c, combat) } else { Ok(()) }
}
