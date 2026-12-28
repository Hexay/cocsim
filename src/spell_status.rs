//! The freeze and stun pulses of a spell.
use super::area_hit::AreaCalls;
use super::ability::immunity_check;
use super::area_falloff::{curve, footprint_clamp};
use super::area_hit::layer_ok;
use super::grid::gather;
use super::projectile_land::ProjCalls;
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::spell_tick::{lv, radius, scalar};
use super::step::is_siege;
use super::target_class::target_class;
use super::target_tests::{dashing, disabled, is_wall};
use super::vt::{x, y};

/// True while the active ability has the untouchable dash property.
pub(super) fn prop_5f(c: &mut impl ProjCalls, obj: Ptr) -> R<bool> {
    let mods = modifier_lookup(c, obj)?;
    Ok(mods != 0 && c.u8(obj, 0x36, "obj+0x36 flags")? & 8 != 0 && immunity_check(c, mods, 0x5f)?)
}

/// Adds a slow entry, unless the object is dashing.
pub(super) fn apply_slow(c: &mut impl AreaCalls, obj: Ptr, ticks: i32, delay: i32, pct: i32) -> R<()> {
    if c.u8(obj, 0x36, "obj+0x36 flags")? & 8 != 0 && dashing(c, obj)? {
        return Ok(());
    }
    c.slow_add(obj, pct, ticks, delay)
}

/// The stun timer only ever extends, and a dashing object is not stunned.
pub(super) fn apply_stun(c: &mut impl Mem, obj: Ptr, ticks: i32) -> R<()> {
    if c.u8(obj, 0x36, "obj+0x36 flags")? & 8 != 0 && dashing(c, obj)? {
        return Ok(());
    }
    let v = c.i32(obj, 0x118, "obj+0x118 stun")?;
    c.set_i32(obj, 0x118, v.max(ticks), "obj+0x118 stun")
}

/// On-hit stun and slow of a melee strike or chain hop. Times are in ms.
pub(super) fn hit_status(c: &mut impl ProjCalls, t: Ptr, stun: i32, slow: i32, pct: i32) -> R<()> {
    if stun > 0 {
        apply_stun(c, t, stun >> 6)?;
    }
    if slow > 0 {
        apply_slow(c, t, slow >> 6, 0, pct)?;
    }
    Ok(())
}

pub fn freeze(c: &mut impl ProjCalls, s: Ptr, ox: i32, oy: i32) -> R<()> {
    let t_ms = lv(c, s, 0x248, "SpellData+0x248 FreezeTimeMS")?;
    if t_ms == 0 {
        return Ok(());
    }
    let w10 = lv(c, s, 0x250, "SpellData+0x250")?;
    let spread_ms = if t_ms.wrapping_sub(w10) >= 0 && w10 > 0 { t_ms - w10 } else { t_ms / 4 };
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    let own_side = scalar(c, s, 0x408, "SpellData+0x408")? != 0 && lv(c, s, 0x1c8, "SpellData+0x1c8 InvisibilityTime")? < 1;
    let side = if own_side { team } else { 1 - team };
    let max = lv(c, s, 0x258, "SpellData+0x258 FreezeStrength")?;
    let has_damage = lv(c, s, 0x108, "SpellData+0x108 Damage")? > 0;
    freeze_area(c, s, ox, oy, t_ms / 64, spread_ms / 64, side, max, has_damage)
}

/// Some gathered object types only get slow entries, see `slow_add`.
#[allow(clippy::too_many_arguments)]
fn freeze_area(c: &mut impl ProjCalls, s: Ptr, ox: i32, oy: i32, t: i32, spread: i32, side: i32, max: i32,
               has_damage: bool) -> R<()> {
    let (cx, cy) = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
    let r = lv(c, s, 0x170, "SpellData+0x170 Radius")?;
    let min = lv(c, s, 0x260, "SpellData+0x260 FreezeMinStrength")?;
    // The strength falls off with distance only when the spell defines a different minimum strength and `MinRadius` is
    // inside `Radius`.
    let min_r = scalar(c, s, 0x3e4, "SpellData+0x3e4 MinRadius")?;
    let falls = min != 0 && min != max && min_r < r;
    let target = c.ptr(s, 0x1d8, "spell+0x1d8 target")?;
    let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    let (r2, min2) = (r.wrapping_mul(r) as u32, min_r.wrapping_mul(min_r) as u32);
    // Buildings with damage are matched by their footprint, everything else by centre.
    let objs = if target != 0 { vec![target] } else { gather(c, (cx, cy), r, false, has_damage)? };
    for obj in objs {
        if target_class(c, obj)? & mask != 0 {
            continue;
        }
        let combat = combat_getter(c, obj)?;
        if combat != 0 && c.u8(combat, 0x27c, "combat+0x27c")? != 0 && team != side {
            continue;
        }
        let hp = hitpoint_getter(c, obj)?;
        if hp != 0 && (c.i32(hp, 0x14, "hp+0x14 team")? != side || (team == side && prop_5f(c, obj)?)
            || c.i32(hp, 0x20, "hp+0x20 hp")? < 1)
        {
            continue;
        }
        let (px, py) = if !has_damage || movement_getter(c, obj)? != 0 || is_siege(c, obj)? {
            (x(c, obj)?, y(c, obj)?)
        } else {
            footprint_clamp(c, cx, cy, obj)?
        };
        let (dx, dy) = (cy.wrapping_sub(py), cx.wrapping_sub(px));
        let d2 = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32;
        let ticks = if r != 0 { t - if r2 != 0 { (d2.wrapping_mul(spread as u32) as i32) / r2 as i32 } else { 0 } } else { t };
        let delay = t - ticks + if t < ticks { 1 } else { 0 };
        let pct = if falls && min2 < d2 { if d2 < r2 { curve(r2, min2, d2, max, min) } else { min } } else { max };
        apply_slow(c, obj, ticks, delay >> 1, pct)?;
    }
    Ok(())
}

/// The targeted object alone if there is one. Otherwise characters in the radius when `chars`, else every object with
/// hitpoints by centre.
pub(super) fn spell_objects(c: &mut impl ProjCalls, s: Ptr, ox: i32, oy: i32, chars: bool) -> R<Vec<Ptr>> {
    let t = c.ptr(s, 0x1d8, "spell+0x1d8 target")?;
    if t != 0 {
        return Ok(vec![t]);
    }
    let (cx, cy) = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
    let r = lv(c, s, 0x170, "SpellData+0x170 Radius")?;
    gather(c, (cx, cy), r, chars, false)
}

/// Invisibility covers every object with hitpoints in the radius, or only the targeted one. The duration only ever
/// extends.
pub fn invisibility(c: &mut impl ProjCalls, s: Ptr, ox: i32, oy: i32) -> R<()> {
    let ms = lv(c, s, 0x1c8, "SpellData+0x1c8 InvisibilityTime")?;
    if ms == 0 {
        return Ok(());
    }
    let ticks = ms / 64;
    let overgrowth = scalar(c, s, 0x484, "SpellData+0x484 Overgrowth")? as u64;
    let objs = spell_objects(c, s, ox, oy, false)?;
    let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    for obj in objs {
        if target_class(c, obj)? & mask != 0 {
            continue;
        }
        let hp = hitpoint_getter(c, obj)?;
        if hp == 0 || (c.i32(hp, 0x14, "hp+0x14 team")? == team && prop_5f(c, obj)?) {
            continue;
        }
        c.write(obj + 0x125, 1, overgrowth, "obj+0x125 Overgrowth hold")?;
        let v = c.i32(obj, 0x110, "obj+0x110 invisible")?;
        c.set_i32(obj, 0x110, v.max(ticks), "obj+0x110 invisible")?;
    }
    Ok(())
}

pub fn stun(c: &mut impl ProjCalls, s: Ptr, ox: i32, oy: i32) -> R<()> {
    let ms = lv(c, s, 0x3f0, "SpellData+0x3f0 StunTimeMS")?;
    if ms == 0 {
        return Ok(());
    }
    let ticks = ms.wrapping_mul(15) / 1000;
    let r = radius(c, s)?;
    let (cx, cy) = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    let layer = c.i32(s, 0x1ac, "spell+0x1ac layer")?;
    let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
    // Team 1 gathers characters only.
    for obj in gather(c, (cx, cy), r, team == 1, true)? {
        let hp = hitpoint_getter(c, obj)?;
        if combat_getter(c, obj)? == 0 || hp == 0 || disabled(c, obj)? || c.i32(hp, 0x20, "hp+0x20 hp")? == 0
            || c.i32(hp, 0x14, "hp+0x14 team")? == team
        {
            continue;
        }
        let immune = target_class(c, obj)? & mask != 0;
        if immune && (c.get_type(obj)? != 0 || is_wall(c, obj)?) {
            continue;
        }
        if !layer_ok(c, obj, layer)? {
            continue;
        }
        if immune {
            // immunity effect vt+0xb0 on +0x10 (render)
            c.set_i32(hp, 0x124, 10, "hp+0x124 immunity effect timer")?;
        } else {
            apply_stun(c, obj, ticks)?;
        }
    }
    Ok(())
}
