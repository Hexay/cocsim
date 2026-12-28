//! The Tornado spell pulse: every enemy ground unit in the radius gets a rotated push toward the centre, scaled by
//! inner and outer falloff.
use super::char_ctor::cdata;
use super::fire_aim::{rotate, set_length};
use super::grid::characters as gather;
use super::leap::DATA_HOUSING;
use super::mem::{Ptr, R};
use super::mover::length;
use super::object::{hitpoint_getter, movement_getter};
use super::projectile_land::ProjCalls;
use super::spell_tick::lv;
use super::step::DEF_SIEGE;
use super::target_tests::{dashing, disabled};

const FORCE: u64 = 0x358;
const FORCE_AIR: u64 = 0x380;

/// `ms` is `TimeBetweenHitsMS`.
pub fn tornado(c: &mut impl ProjCalls, s: Ptr, centre: (i32, i32), radius: i32, ms: i32) -> R<()> {
    let rot = lv(c, s, 0x3a8, "SpellData+0x3a8 TornadoRotationSpeed")?;
    let inner = (lv(c, s, 0x3b8, "SpellData+0x3b8 TornadoInnerRadius")? << 9) / 100;
    let to_centre = (lv(c, s, 0x3b0, "SpellData+0x3b0 TornadoSpeedTowardsCenter")? << 9) / 100;
    let inner_pct = lv(c, s, 0x3c0, "SpellData+0x3c0 TornadoInnerForcePercent")?;
    let outer_pct = lv(c, s, 0x3c8, "SpellData+0x3c8 TornadoOuterForcePercent")?;
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    let shrink = -(to_centre.wrapping_mul(ms) / 1000);
    for obj in gather(c, centre, radius)? {
        let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
        if cdata(c, data, 0x233, "CharacterData+0x233 IsTotem")? != 0 {
            continue;
        }
        let mov = movement_getter(c, obj)?;
        if mov == 0 || disabled(c, obj)? || c.u8(mov, 0x198, "mov+0x198 straight")? != 0
            || c.i32(mov, 0x5c, "mov+0x5c leap remaining")? >= 1 {
            continue;
        }
        let hp = hitpoint_getter(c, obj)?;
        if hp == 0 || c.i32(hp, 0x20, "hp+0x20 hp")? == 0 {
            continue;
        }
        let side = c.i32(hp, 0x14, "hp+0x14 team")?;
        if side == team {
            continue;
        }
        let d = (centre.0.wrapping_sub(c.i32(obj, 0x20, "obj+0x20 x")?), centre.1.wrapping_sub(c.i32(obj, 0x24, "obj+0x24 y")?));
        let len = length(d);
        let pct = if len != inner && inner <= len {
            let f = if radius != inner { (len - inner).wrapping_mul(100) / (radius - inner) } else { 0 };
            (100 - f).wrapping_mul(inner_pct - outer_pct) / 100 + outer_pct
        } else {
            inner_pct
        };
        let force = force(c, s, obj, data)?;
        let mut v = d;
        if inner < len {
            v = set_length(v, len.wrapping_add(shrink).max(0x10));
        }
        v = rotate(v, rot.wrapping_mul(ms) / 1000);
        let push = set_length((d.0.wrapping_sub(v.0), d.1.wrapping_sub(v.1)), ((force << 9) / 100).wrapping_mul(pct) / 100);
        push_start(c, obj, mov, push, ms, 20, side == 1)?;
    }
    Ok(())
}

/// `TornadoForce` of the unit's tier, which depends on housing space. Sieges use a fixed global tier.
fn force(c: &mut impl ProjCalls, s: Ptr, obj: Ptr, data: Ptr) -> R<i32> {
    let tier = if cdata(c, data, DEF_SIEGE, "CharacterData siege (vt+0xc0 == 3)")? != 0 {
        c.global_i32(0x528)?
    } else {
        let level = c.i32(obj, 0x140, "obj+0x140 level")?;
        (c.level_word(data, DATA_HOUSING, level, "CharacterData HousingSpace")? as i32 - 1) / 3
    };
    let base = if cdata(c, data, 0x230, "CharacterData+0x230 IsFlying")? & 1 != 0 { FORCE_AIR } else { FORCE };
    lv(c, s, base + 8 * tier.clamp(0, 4) as u64, "SpellData TornadoForce")
}

/// Starts or strengthens a push. A dashing unit's push is cleared, and the magnitude caps at 100.
fn push_start(c: &mut impl ProjCalls, obj: Ptr, mov: Ptr, push: (i32, i32), ms: i32, add: i32, through: bool) -> R<()> {
    if dashing(c, obj)? {
        c.set_i32(mov, 0x128, 0, "mov+0x128 push ms")?;
        return c.set_i32(mov, 0x12c, 0, "mov+0x12c push magnitude");
    }
    let mag = c.i32(mov, 0x12c, "mov+0x12c push magnitude")?.wrapping_add(add).clamp(0, 100);
    c.set_i32(mov, 0x128, ms, "mov+0x128 push ms")?;
    c.set_i32(mov, 0x12c, mag, "mov+0x12c push magnitude")?;
    c.set_i32(mov, 0x120, (push.0 << 4) / 1000, "mov+0x120 push dx")?;
    c.set_i32(mov, 0x124, (push.1 << 4) / 1000, "mov+0x124 push dy")?;
    c.write(mov + 0x130, 1, through as u64, "mov+0x130")
}
