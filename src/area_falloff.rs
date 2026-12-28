//! Area damage that falls off with distance from the centre.
use super::area_hit::{Area, AreaCalls, damage_hit, filter, preferred};
use super::mem::{Ptr, R};
use super::squad_defer::Squads;
use super::vt::{flies, height, width, x, y};

/// p7 min damage, p8 inner radius, p26 min radius (FalloffDamageNotAppliedInsideMinRadius); `a.radius` is p5 = p9.
pub struct Falloff {
    pub a: Area,
    pub min_damage: i32,
    pub inner: i32,
    pub min_radius: i32,
}

pub fn area_falloff(c: &mut impl AreaCalls, f: &Falloff) -> R<()> {
    let a = &f.a;
    let chars_only = (a.damage > 0 && a.team == 1) || (a.damage < 0 && a.team == 0);
    let mut squads = Squads::default();
    for obj in super::grid::gather(c, (a.x, a.y), a.radius, chars_only, true)? {
        if !squads.defer(c, (a.x, a.y), a.damage, a.team, obj)? {
            victim(c, f, obj, None)?;
        }
    }
    for obj in squads.take() {
        victim(c, f, obj, Some(&mut squads))?;
    }
    Ok(())
}

/// The point on the victim that distance is measured to.
fn point(c: &mut impl AreaCalls, a: &Area, obj: Ptr, mov: Ptr) -> R<(i32, i32)> {
    if mov == 0 && !flies(c, obj)? {
        return footprint_clamp(c, a.x, a.y, obj);
    }
    Ok((x(c, obj)?, y(c, obj)?))
}

/// Falls from `full` at the inner radius to `min` at the outer one along a squared curve. Freeze strength uses it too.
pub(super) fn curve(outer: u32, inner: u32, d2: u32, full: i32, min: i32) -> i32 {
    let span = outer.wrapping_sub(inner) as i32 as i64;
    let frac = if span != 0 { ((outer as u64 - d2 as u64) * 1000) as i64 / span } else { 0 };
    let sq = ((frac * frac) as u64 / 1000) as i64;
    (sq * full.wrapping_sub(min) as i64 / 1000) as i32 + min
}

/// The point of `obj`'s footprint [x, x + 512·W − 1] nearest (ax, ay).
pub(super) fn footprint_clamp(c: &mut impl AreaCalls, ax: i32, ay: i32, obj: Ptr) -> R<(i32, i32)> {
    let (px, py) = (c.i32(obj, 0x20, "obj+0x20 x")?, c.i32(obj, 0x24, "obj+0x24 y")?);
    let hx = px.wrapping_add(width(c, obj)?.wrapping_mul(0x200)) - 1;
    let hy = py.wrapping_add(height(c, obj)?.wrapping_mul(0x200)) - 1;
    let cx = if ax <= px { px } else if hx <= ax { hx } else { ax };
    let cy = if ay <= py { py } else if hy <= ay { hy } else { ay };
    Ok((cx, cy))
}

fn victim(c: &mut impl AreaCalls, f: &Falloff, obj: Ptr, squads: Option<&mut Squads>) -> R<()> {
    let a = &f.a;
    let Some((hp, mov)) = filter(c, a, obj)? else { return Ok(()) };
    let (px, py) = point(c, a, obj, mov)?;
    let (dx, dy) = (a.x.wrapping_sub(px), a.y.wrapping_sub(py));
    let d2 = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32;
    if d2 < f.min_radius.wrapping_mul(f.min_radius) as u32 {
        if !a.hide_vfx {
            c.set_i32(hp, 0x124, 10, "hp+0x124 immunity effect timer")?;
        }
        return Ok(());
    }
    if let Some(s) = squads && !s.admit(c, obj)? {
        return Ok(());
    }
    let outer = a.radius.wrapping_mul(a.radius) as u32;
    let inner = f.inner.wrapping_mul(f.inner) as u32;
    let mut d = a.damage;
    if inner < d2 {
        d = f.min_damage;
        if d2 < outer {
            d = curve(outer, inner, d2, a.damage, f.min_damage);
        }
    }
    if preferred(c, a.class, obj)? {
        d = d.wrapping_mul(a.class_pct) / 100;
    }
    damage_hit(c, a, obj, hp, mov, d)
}
