//! The every-sub-step part of combat: the activation delay, the wind-up, target groups and turret angle.
use super::ability::{fight_with_groups, immunity_check, reflect_behavior, reflects_damage_flag};
use super::combat_tick::dt_gate;
use super::layout::{Combat, Hitpoint, Object};
use super::mem::{ADDR_MASK, Mem, Ptr, R};
use super::object::{hitpoint_getter, modifier_lookup};
use super::group::group_tick;
use super::tick_calls::TickCalls;

/// What `subtick` reads of the weapon's data, which no step changes.
#[derive(Clone, Copy)]
pub struct Weapon {
    reflects: bool,
    groups: bool,
}

impl Weapon {
    pub fn read(c: &mut impl Mem, combat: Ptr) -> R<Self> {
        let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
        Ok(Weapon { reflects: c.u8(data, 0x24e, "data+0x24e")? != 0, groups: c.u8(data, 0xdd, "data+0xdd TargetGroups")? != 0 })
    }
}

/// Whether `subtick` is known to change nothing.
pub fn idle(c: &mut impl Mem, combat: Ptr, w: Weapon) -> bool {
    idle_now(c, combat, w).unwrap_or(false)
}

fn idle_now(c: &mut impl Mem, combat: Ptr, w: Weapon) -> Option<bool> {
    let own = c.view::<Combat>(combat)?;
    if own.active() == 0 {
        return Some(true);
    }
    if own.activation_delay() >= 1 || w.reflects || w.groups || own.group_heading() != 0 {
        return Some(false);
    }
    let groups = own.groups() != 0;
    let owner = c.view::<Object>(own.owner() & ADDR_MASK)?;
    let (hp, mods) = (owner.hitpoint()?, owner.abilities()?);
    let passive = hp != 0 && c.view::<Hitpoint>(hp)?.team() == 1;
    if mods == 0 {
        return Some(passive || !groups);
    }
    // an ability's own flags decide instead
    if c.active_property(mods, 0x16).ok()? {
        return Some(false);
    }
    Some(passive || !groups && !c.active_property(mods, 0x26).ok()?)
}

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
