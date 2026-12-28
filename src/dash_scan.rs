//! The penetrating dash of the Rocket Backpack: while active, each enemy near the owner takes the damage once.
use super::ability::data_has_property;
use super::area_hit::{AreaCalls, targetable};
use super::hit::{HP, hit};
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, hitpoint_getter, movement_getter};
use super::run_list::grow;
use super::target_tests::{disabled, hits_both_layers};
use super::vt::{flies, height, width, x, y};

pub const HIT_LIST: u64 = 0xb8;

/// The scan inputs of one active property-0x31 ability (None: the scan returns at once).
struct Dash {
    owner: Ptr,
    r: i32,
    team: i32,
    air: bool,
    ground: bool,
}

fn dash(c: &mut impl Mem, ab: Ptr) -> R<Option<Dash>> {
    let data = c.ptr(ab, 0x18, "ability+0x18 data")?;
    if !data_has_property(c, data, 0x31)? || c.ptr(ab, HIT_LIST, "ability+0xb8 hit list")? == 0 {
        return Ok(None);
    }
    let r = c.i32(data, 0x20c, "ability data+0x20c ActAsPenetratingRadius")?;
    if r <= 0 {
        return Ok(None);
    }
    let own_hp = c.ptr(ab, 0x48, "ability+0x48 hitpoint")?;
    let mut team = if own_hp == 0 { -1 } else { c.i32(own_hp, 0x14, "hp+0x14 team")? };
    if team >= 0 && c.u8(data, 0x3e4, "ability data+0x3e4 team flip")? != 0 {
        team = 1 - team;
    }
    Ok(Some(Dash {
        owner: c.ptr(ab, 0x38, "ability+0x38 owner")?,
        r,
        team,
        air: c.u8(data, 0x214, "ability data+0x214 air targets")? != 0,
        ground: c.u8(data, 0x215, "ability data+0x215 ground targets")? != 0,
    }))
}

pub fn scan(c: &mut impl AreaCalls, ab: Ptr) -> R<()> {
    let Some(d) = dash(c, ab)? else { return Ok(()) };
    let at = (x(c, d.owner)?, y(c, d.owner)?);
    let data = c.ptr(ab, 0x18, "ability+0x18 data")?;
    let dmg = c.i32(data, 0x210, "ability data+0x210 ActAsPenetratingDamage")?;
    let src_gid = c.i32(d.owner, 0x30, "obj+0x30 gid")?;
    for obj in c.area_objects(false)? {
        let Some(hp) = in_reach(c, &d, obj, at)? else { continue };
        let list = c.ptr(ab, HIT_LIST, "ability+0xb8 hit list")?;
        if c.ptr_list(list, 0, 0xc, "dash hit list")?.contains(&obj) {
            continue;
        }
        hit(c, hp, dmg, src_gid, d.owner)?;
        push(c, list, obj)?;
    }
    Ok(())
}

/// Returns the victim's hitpoint component when it can be hit from `at`, otherwise None.
fn in_reach(c: &mut impl AreaCalls, d: &Dash, obj: Ptr, at: (i32, i32)) -> R<Option<Ptr>> {
    let hp = hitpoint_getter(c, obj)?;
    if hp == 0 || disabled(c, obj)? || c.i32(hp, 0x14, "hp+0x14 team")? == d.team || c.hp_i32(hp, HP, "hp+0x20 hp")? <= 0 {
        return Ok(None);
    }
    let combat = combat_getter(c, obj)?;
    if combat != 0 && (c.i32(combat, 0x278, "combat+0x278")? >= 1 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
        return Ok(None);
    }
    if !targetable(c, obj)? || !layer_ok(c, obj, d.air, d.ground)? {
        return Ok(None);
    }
    let (px, py) = if movement_getter(c, obj)? == 0 {
        let (bx, by) = (c.i32(obj, 0x20, "obj+0x20 x")?, c.i32(obj, 0x24, "obj+0x24 y")?);
        (clamp(at.0, bx, bx.wrapping_add(width(c, obj)?.wrapping_mul(0x200)).wrapping_sub(1)),
         clamp(at.1, by, by.wrapping_add(height(c, obj)?.wrapping_mul(0x200)).wrapping_sub(1)))
    } else {
        (x(c, obj)?, y(c, obj)?)
    };
    let (dx, dy) = (px.wrapping_sub(at.0), py.wrapping_sub(at.1));
    let near = dx.wrapping_abs() <= d.r && dy.wrapping_abs() <= d.r
        && (dy.wrapping_mul(dy).wrapping_add(dx.wrapping_mul(dx)) as u32) <= (d.r.wrapping_mul(d.r) as u32);
    Ok(near.then_some(hp))
}

/// The low bound wins when the box is inverted (it is tested last).
fn clamp(v: i32, lo: i32, hi: i32) -> i32 {
    if v <= lo { lo } else if hi <= v { hi } else { v }
}

/// A dash that hits one layer only needs the victim on that layer.
fn layer_ok(c: &mut impl Mem, obj: Ptr, air: bool, ground: bool) -> R<bool> {
    if air == ground || flies(c, obj)? == air {
        return Ok(true);
    }
    hits_both_layers(c, obj)
}

fn push(c: &mut impl Mem, list: Ptr, obj: Ptr) -> R<()> {
    let n = c.i32(list, 0xc, "dash hit list count")?;
    if n == c.i32(list, 8, "dash hit list capacity")? {
        grow(c, list, n, "dash hit list")?;
    }
    let data = c.ptr(list, 0, "dash hit list data")?;
    c.write(data.wrapping_add(8 * n as u64), 8, obj, "dash hit list entry")?;
    c.set_i32(list, 0xc, n + 1, "dash hit list count")
}

/// Rebuilds the victim list of a dash loaded mid-flight from its current position. None unless the dash is a single
/// straight segment.
pub fn hit_before(c: &mut impl AreaCalls, ab: Ptr) -> R<Option<Vec<Ptr>>> {
    if c.u8(ab, 0xca, "ability+0xca active")? == 0 {
        return Ok(None);
    }
    let Some(d) = dash(c, ab)? else { return Ok(None) };
    let mov = movement_getter(c, d.owner)?;
    if mov == 0 || c.i32(mov, 0x9c, "mov+0x9c path count")? != 1 {
        return Ok(None);
    }
    let at = (x(c, d.owner)?, y(c, d.owner)?);
    let mut out = Vec::new();
    for obj in c.area_objects(false)? {
        if in_reach(c, &d, obj, at)?.is_some() {
            out.push(obj);
        }
    }
    Ok(Some(out))
}
