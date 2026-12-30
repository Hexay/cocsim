//! Per-class behaviour of characters and buildings, plus the geometry helpers built on it.
use super::mem::{DEF_CLASS_71, Mem, Ptr, R, missing};
use super::object::movement_getter;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Character,
    Building,
}

fn class(m: &mut impl Mem, obj: Ptr) -> R<Class> {
    match m.get_type(obj)? {
        1 => Ok(Class::Character),
        0 => Ok(Class::Building),
        t => missing(format!("vtable of type {t}")),
    }
}

fn building_data(m: &mut impl Mem, obj: Ptr, off: u64, what: &str) -> R<i32> {
    let data = m.ptr(obj, 0x18, "obj+0x18 data")?;
    Ok(m.def_word(data, off, what)? as i32)
}

pub fn width(m: &mut impl Mem, obj: Ptr) -> R<i32> {
    if let Some(p) = m.placed(obj) {
        return Ok(p.size.width);
    }
    match class(m, obj)? {
        Class::Character => Ok(1),
        Class::Building => building_data(m, obj, 0xb4, "BuildingData+0xb4 Width"),
    }
}

pub fn height(m: &mut impl Mem, obj: Ptr) -> R<i32> {
    if let Some(p) = m.placed(obj) {
        return Ok(p.size.height);
    }
    match class(m, obj)? {
        Class::Character => Ok(1),
        Class::Building => building_data(m, obj, 0xb8, "BuildingData+0xb8 Height"),
    }
}

/// Footprint inset: 1 for characters, 0 for walls, else Width − BuildingW (at least 1).
pub fn inset(m: &mut impl Mem, obj: Ptr) -> R<i32> {
    if let Some(p) = m.placed(obj) {
        return Ok(p.size.inset);
    }
    match class(m, obj)? {
        Class::Character => Ok(1),
        Class::Building => {
            if building_data(m, obj, DEF_CLASS_71, "BuildingClass+0x71")? != 0 {
                return Ok(0);
            }
            let d = width(m, obj)?.wrapping_sub(building_data(m, obj, 0xbc, "BuildingData+0xbc BuildingW")?);
            Ok(if d > 1 { d } else { 1 })
        }
    }
}

/// For a building, its centre.
/// `x` and `y`.
pub fn centre(m: &mut impl Mem, obj: Ptr) -> R<(i32, i32)> {
    if let Some(p) = m.placed(obj) {
        return Ok(p.centre());
    }
    Ok((x(m, obj)?, y(m, obj)?))
}

/// For a building, its centre.
pub fn x(m: &mut impl Mem, obj: Ptr) -> R<i32> {
    if let Some(p) = m.placed(obj) {
        return Ok(p.centre().0);
    }
    let x = m.i32(obj, 0x20, "obj+0x20 x")?;
    match class(m, obj)? {
        Class::Character => Ok(x),
        Class::Building => Ok(x.wrapping_add(width(m, obj)? << 8)),
    }
}

/// For a building, its centre.
pub fn y(m: &mut impl Mem, obj: Ptr) -> R<i32> {
    if let Some(p) = m.placed(obj) {
        return Ok(p.centre().1);
    }
    let y = m.i32(obj, 0x24, "obj+0x24 y")?;
    match class(m, obj)? {
        Class::Character => Ok(y),
        Class::Building => Ok(y.wrapping_add(height(m, obj)? << 8)),
    }
}

pub fn flies(m: &mut impl Mem, obj: Ptr) -> R<bool> {
    match class(m, obj)? {
        Class::Character => Ok(m.u8(obj, 0x190, "char+0x190 flying")? != 0),
        Class::Building => {
            let mov = movement_getter(m, obj)?;
            Ok(mov != 0 && m.u8(mov, 0x199, "mov+0x199 flying")? != 0)
        }
    }
}

/// Data vt+0x38 getDataType: the table index, GlobalID / 1e6 − 1 (0x1b heroes).
pub fn data_type(m: &mut impl Mem, data: Ptr) -> R<i32> {
    Ok(m.i32(data, 0x18, "data+0x18 GlobalID")? / 1_000_000 - 1)
}

pub fn dist2(m: &mut impl Mem, a: Ptr, b: Ptr) -> R<i32> {
    let ((ax, ay), (bx, by)) = (centre(m, a)?, centre(m, b)?);
    let (dx, dy) = (ax.wrapping_sub(bx), ay.wrapping_sub(by));
    Ok(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)))
}

/// The point of `t` nearest (px, py): a character's centre, else a point of the building's inset footprint.
pub fn box_point(m: &mut impl Mem, px: i32, py: i32, t: Ptr) -> R<(i32, i32)> {
    if let Some(p) = m.placed(t) {
        if !p.building {
            return Ok((p.x, p.y));
        }
        let inset = p.size.inset.wrapping_mul(0x100);
        let side = |p: i32, at: i32, n: i32| clamp(p, at.wrapping_add(inset), at.wrapping_add(!inset).wrapping_add(n.wrapping_mul(0x200)));
        return Ok((side(px, p.x, p.size.width), side(py, p.y, p.size.height)));
    }
    if m.get_type(t)? == 1 {
        return centre(m, t);
    }
    let inset = inset(m, t)?.wrapping_mul(0x100);
    let tx = m.i32(t, 0x20, "obj+0x20 x")?;
    let ty = m.i32(t, 0x24, "obj+0x24 y")?;
    let w = width(m, t)?;
    let qx = clamp(px, tx.wrapping_add(inset), tx.wrapping_add(!inset).wrapping_add(w.wrapping_mul(0x200)));
    let h = height(m, t)?;
    let qy = clamp(py, ty.wrapping_add(inset), ty.wrapping_add(!inset).wrapping_add(h.wrapping_mul(0x200)));
    Ok((qx, qy))
}

/// Squared distance from the master to `t`: between centres when flying, else to the inset footprint.
pub fn master_d2(m: &mut impl Mem, flying: bool, t: Ptr, master: Ptr) -> R<i32> {
    if flying {
        return dist2(m, master, t);
    }
    let (mx, my) = centre(m, master)?;
    let (qx, qy) = box_point(m, mx, my, t)?;
    let (dx, dy) = (qx.wrapping_sub(mx), qy.wrapping_sub(my));
    Ok(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)))
}

/// The low bound wins when the box is inverted (it is tested last).
fn clamp(p: i32, lo: i32, hi: i32) -> i32 {
    if p <= lo {
        lo
    } else if hi <= p {
        hi
    } else {
        p
    }
}

/// Degrees wrapped into [−180, 180).
pub fn angle_norm(a: i32) -> i32 {
    let r = a % 360;
    let r = if r < 0 { r + 360 } else { r } as u32;
    if r < 180 { r as i32 } else { r as i32 - 360 }
}
