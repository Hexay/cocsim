//! The second damage of an attack that has a splash radius, with optional falloff by distance.
use super::ability::{ability_air, ability_ground, hero_percent_override, immunity_check};
use super::area_falloff::{Falloff, area_falloff};
use super::area_hit::{Area, AreaCalls, area_hit};
use super::mem::{Mem, Ptr, R, missing};
use super::object::{hitpoint_getter, modifier_lookup};
use super::range::level_index;
use super::strike::class_pair;

/// Returns 0 for air only, 1 for ground only and 2 for both.
pub(crate) fn attack_layer(c: &mut impl Mem, combat: Ptr, mode: i32) -> R<i32> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let bits = c.i32(combat, 0x2ac, "combat+0x2ac alt-range bits")? as u32;
    let col = if bits & 1u32.wrapping_shl(mode as u32) != 0 { 6 } else { 0 };
    let mods = modifier_lookup(c, owner)?;
    let mut air = c.u8(data, 0xd1 + col, "data+0xd1 AirTargets")? != 0;
    if mods != 0 && immunity_check(c, mods, 5)? {
        air |= ability_air(c, mods)?;
    }
    if !air {
        return Ok(1);
    }
    let mut ground = c.u8(data, 0xd2 + col, "data+0xd2 GroundTargets")? != 0;
    if mods != 0 && immunity_check(c, mods, 6)? {
        ground |= ability_ground(c, mods)?;
    }
    Ok(if ground { 2 } else { 0 })
}

/// The landing of slot `slot`'s Damage2 point.
pub fn damage2_land(c: &mut impl AreaCalls, combat: Ptr, slot: u32) -> R<()> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let radius = c.i32(data, 0x13c, "data+0x13c Damage2Radius")?;
    if radius < 1 {
        return Ok(());
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let mode = level_index(c, level)?;
    let layer = attack_layer(c, combat, mode)?;
    let (class, class_pct) = class_pair(c, combat)?;
    let damage = c.i32(data, 0x138, "data+0x138 Damage2")?;
    let min = c.i32(data, 0x144, "data+0x144 Damage2Min")?;
    let mods = modifier_lookup(c, owner)?;
    let hero_pct = if mods != 0 && immunity_check(c, mods, 0x6e)? {
        hero_percent_override(c, mods)?
    } else {
        c.i32(data, 0x240, "data+0x240 hero percent")?
    };
    let s = combat + 4 * slot as u64;
    let ohp = hitpoint_getter(c, owner)?;
    let a = Area {
        src_gid: c.i32(owner, 0x30, "obj+0x30 gid")?, x: c.i32(s, 0x418, "+0x418 Damage2 x")?,
        y: c.i32(s, 0x440, "+0x440 Damage2 y")?, radius, damage, class, class_pct,
        team: c.i32(ohp, 0x14, "hp+0x14 team")?, layer, mask: (damage >> 31 & 0x3c) as u32,
        push: c.i32(data, 0xe0, "data+0xe0 pushback")?, push_time: c.i32(data, 0xe4, "data+0xe4 PushbackTime")?,
        push_limit: c.i32(data, 0xe8, "data+0xe8 PushbackHousingLimit")?, hero_pct, src: owner,
        wall_pct: 100, slow: 0, cone: 0, aim: 0, reflect: true, hide_vfx: false,
    };
    if min < 1 || min == damage {
        return area_hit(c, &a);
    }
    // area_falloff.rs uses p5 for both the gather and the outer falloff radius (p9)
    if c.i32(data, 0x14c, "data+0x14c Damage2FalloffEnd")? != radius {
        return missing("unsupported Damage2 falloff end ≠ Damage2Radius");
    }
    let inner = c.i32(data, 0x148, "data+0x148 Damage2FalloffStart")?;
    area_falloff(c, &Falloff { a, min_damage: min, inner, min_radius: 0 })
}
