//! Turret angle of each building once the base has loaded: a cone defense faces its layout's aim angle, and other armed
//! buildings face away from the Town Hall.
use super::mem::{Mem, Ptr, R};
use super::mover::atan2deg;
use super::vt;

/// The Worker flag of a building class.
const CLASS_WORKER: u64 = 0x370_0074;

/// `town_hall(i)` is entry i of the side's Town Hall list, 0 when none.
pub fn turret_at_load(c: &mut impl Mem, bld: Ptr, town_hall: impl Fn(i32) -> Ptr) -> R<()> {
    let combat = c.ptr(bld, 0x40, "bld+0x40 combat")?;
    if combat == 0 || c.i32(bld, 0x34, "bld+0x34 components")? >> 1 & 1 == 0 {
        return Ok(());
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if c.i32(data, 0x134, "data+0x134 TargetingConeAngle")? >= 1 {
        let level = c.ptr(bld, 8, "obj+0x8 level")?;
        let side = if c.i32(bld, 0x2c, "obj+0x2c team")? != 1 { 0x3bc } else { 0x3c4 };
        let idx = c.i32(level, side, "level+0x3bc / +0x3c4 aim slot")?;
        let aim = c.i32(combat, 0x2b4 + 4 * idx as i64 as u64, "combat+0x2b4 aim angles")?;
        return c.set_i32(bld, 0x15c, aim.wrapping_mul(1000), "bld+0x15c turret angle");
    }
    let bdata = c.ptr(bld, 0x18, "bld+0x18 data")?;
    if c.def_word(bdata, CLASS_WORKER, "BuildingClass +0x74 Worker")? != 0 {
        return c.write(bld + 0x177, 1, 0, "bld+0x177 slewed");
    }
    let th = town_hall(c.i32(bld, 0x28, "bld+0x28 side index")?);
    if th == 0 {
        return Ok(());
    }
    let (dx, dy) = (vt::x(c, bld)?.wrapping_sub(vt::x(c, th)?), vt::y(c, bld)?.wrapping_sub(vt::y(c, th)?));
    c.set_i32(bld, 0x15c, atan2deg((dx, dy)).wrapping_mul(1000), "bld+0x15c turret angle")
}
