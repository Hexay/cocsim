//! Range tests for attacking units, including pet and flyer reach. The range test and distance key also store the
//! distance and aim angle on the combat component.
use super::ability::{immunity_check, min_range_override, range_override};
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, modifier_lookup, movement_getter};
use super::vt::{angle_norm, box_point, data_type, dist2, flies, inset, width, x, y};

/// The level's attack mode index.
pub fn level_index(m: &mut impl Mem, level: Ptr) -> R<i32> {
    let lgm = m.ptr(level, 0x58, "level+0x58 game mode")?;
    let cfg = m.ptr(lgm, 0x18, "lgm+0x18")?;
    if m.i32(cfg, 0x240, "lgm[+0x18]+0x240")? == 1 {
        let (s0, s1) = (m.i32(lgm, 0, "lgm+0 state")?, m.i32(lgm, 4, "lgm+4")?);
        if !(s1 == 5 && s0 == 4) && m.u8(level, 0x250, "level+0x250")? != 0 {
            return Ok(7);
        }
    }
    if m.i32(level, 0x270, "level+0x270")? | 2 != 7 {
        let (s0, s1) = (m.i32(lgm, 0, "lgm+0 state")?, m.i32(lgm, 4, "lgm+4")?);
        let sub = if s0 == 4 { s1 as u32 } else { u32::MAX };
        let hit = sub <= 5 && (1u32 << (sub & 31)) & 0x3a != 0;
        if !hit && !(s0 == 1 && m.i32(lgm, 8, "lgm+8")? == 1) {
            let off = if m.i32(cfg, 0x490, "lgm[+0x18]+0x490")? == 0 { 0x3bc } else { 0x3c4 };
            return m.i32(level, off, "level attack-mode index");
        }
    }
    m.i32(level, 0x3c0, "level+0x3c0 attack-mode index")
}

fn combat_level_index(m: &mut impl Mem, combat: Ptr) -> R<i32> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let level = m.ptr(owner, 8, "obj+0x8 level")?;
    level_index(m, level)
}

/// Attack range in 1/512 tile, using the alternate range for flying heroes and attack modes that select it, unless an
/// ability overrides it. `idx` None means the level's mode.
pub fn attack_range(m: &mut impl Mem, combat: Ptr, idx: Option<i32>, alt: bool) -> R<i32> {
    let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
    let mut r = m.i32(data, 0xc, "data+0xc AttackRange")?;
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    if m.get_type(owner)? == 1 {
        let odata = m.ptr(owner, 0x18, "obj+0x18 data")?;
        if data_type(m, odata)? == 0x1b && m.u8(owner, 0x190, "char+0x190 flying")? != 0 {
            let a = m.i32(data, 0x10, "data+0x10 AltAttackRange")?;
            if a > 0 {
                r = a;
            }
        }
    }
    let bits = m.i32(combat, if alt { 0x2b0 } else { 0x2ac }, "combat+0x2ac alt-range bits")? as u32;
    if bits != 0 {
        let i = match idx {
            Some(i) => i,
            None => combat_level_index(m, combat)?,
        };
        if bits >> (i & 31) & 1 != 0 {
            r = m.i32(data, 0x10, "data+0x10 AltAttackRange")?;
        }
    }
    let mods = modifier_lookup(m, owner)?;
    if mods != 0 && immunity_check(m, mods, 0)? {
        return range_override(m, mods);
    }
    Ok(r)
}

/// Where the owner stands: its movement position (+0x18 path → +0x58, i.e. mov +0x70 / +0x74) or vt+0x38 / +0x40.
fn owner_xy(m: &mut impl Mem, owner: Ptr) -> R<(i32, i32)> {
    let mov = movement_getter(m, owner)?;
    if mov != 0 {
        return Ok((m.i32(mov, 0x70, "mov+0x70 x")?, m.i32(mov, 0x74, "mov+0x74 y")?));
    }
    Ok((x(m, owner)?, y(m, owner)?))
}

fn d2(ax: i32, ay: i32, bx: i32, by: i32) -> i32 {
    let (dx, dy) = (bx.wrapping_sub(ax), by.wrapping_sub(ay));
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

fn store_aim(m: &mut impl Mem, combat: Ptr, a: i32, b: i32) -> R<()> {
    m.set_i32(combat, 0xa8, a, "combat+0xa8 aim")?;
    m.set_i32(combat, 0xac, b, "combat+0xac aim")
}

/// Arctangent in degrees, matching the game's results.
fn atan2_deg(x: i32, y: i32) -> R<i32> {
    Ok(crate::client_trig::atan2deg(x, y) as i32)
}

/// Stores squared distance and aim angle from owner to target. A ground unit measures to a building's box, otherwise to
/// the centre, and the angle is only computed for cone weapons.
pub fn range_d2(m: &mut impl Mem, combat: Ptr, t: Ptr) -> R<(i32, i32)> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let (px, py) = owner_xy(m, owner)?;
    let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
    let (d, ax, ay);
    if !flies(m, owner)? && m.get_type(t)? != 1 {
        let (qx, qy) = box_point(m, px, py, t)?;
        store_aim(m, combat, qx, qy)?;
        d = d2(px, py, qx, qy);
        (ax, ay) = (qx.wrapping_sub(px), qy.wrapping_sub(py));
    } else {
        d = dist2(m, owner, t)?;
        if m.i32(data, 0x134, "data+0x134 TargetingConeAngle")? < 1 {
            store_aim(m, combat, d, 0)?;
            return Ok((d, 0));
        }
        (ax, ay) = (x(m, t)?.wrapping_sub(px), y(m, t)?.wrapping_sub(py));
    }
    let angle = if m.i32(data, 0x134, "data+0x134 TargetingConeAngle")? < 1 { 0 } else { angle_norm(atan2_deg(ax, ay)?) };
    store_aim(m, combat, d, angle)?;
    Ok((d, angle))
}

/// i32 `v · pct / 100`, truncating (the client's magic-number division).
fn pct_of(v: i32, pct: i32) -> i32 {
    v.wrapping_mul(pct) / 100
}

pub fn in_range(m: &mut impl Mem, combat: Ptr, t: Ptr, pct: i32) -> R<bool> {
    let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
    let cone = m.i32(data, 0x134, "data+0x134 TargetingConeAngle")?;
    let mut idx = None;
    let facing = if cone != 0 {
        let i = combat_level_index(m, combat)?;
        idx = Some(i);
        m.i32(combat + 4 * i as i64 as u64, 0x2b4, "combat+0x2b4 facing")?
    } else {
        0
    };
    let (d, angle) = range_d2(m, combat, t)?;
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    if !flies(m, owner)? && m.get_type(t)? != 1 {
        let r = pct_of(attack_range(m, combat, idx, false)?, pct);
        if d > r.wrapping_mul(r) {
            return Ok(false);
        }
        return cone_ok(m, data, facing, angle);
    }
    // Applies when the owner flies or the target is a character.
    let mut min = m.i32(data, 0x30, "data+0x30 MinAttackRange")?;
    let mods = modifier_lookup(m, owner)?;
    if mods != 0 && immunity_check(m, mods, 1)? {
        min = min_range_override(m, mods)?;
    }
    if d < min.wrapping_mul(min) {
        return Ok(false);
    }
    let extra = if m.global_u8(0x5ad)? == 0 && flies(m, owner)? {
        (width(m, t)?.wrapping_sub(inset(m, t)?)).max(2) << 8
    } else {
        0x100
    };
    let r = pct_of(attack_range(m, combat, idx, false)?.wrapping_add(extra), pct);
    if d > r.wrapping_mul(r) {
        return Ok(false);
    }
    // A splash centred on the attacker must also reach the target.
    if m.u8(data, 0xdb, "data+0xdb SelfAsAoeCenter")? != 0
        && r > m.i32(data, 0x2c, "data+0x2c DamageRadius")?
        && m.get_type(owner)? == 1
    {
        let dr = m.i32(data, 0x2c, "data+0x2c DamageRadius")?;
        let (px, py) = owner_xy(m, owner)?;
        let (qx, qy) = box_point(m, px, py, t)?;
        store_aim(m, combat, qx, qy)?;
        if d2(px, py, qx, qy) as u32 > dr.wrapping_mul(dr) as u32 {
            return Ok(false);
        }
    }
    cone_ok(m, data, facing, angle)
}

/// Within half the cone angle of the facing.
fn cone_ok(m: &mut impl Mem, data: Ptr, facing: i32, angle: i32) -> R<bool> {
    let cone = m.i32(data, 0x134, "data+0x134 TargetingConeAngle")?;
    if cone < 1 {
        return Ok(true);
    }
    let off = angle_norm(angle.wrapping_sub(angle_norm(facing))).abs();
    Ok(off <= (cone + (cone < 0) as i32) >> 1)
}

/// Box distance for a ground unit attacking a building, else squared centre distance.
pub fn d2_key(m: &mut impl Mem, combat: Ptr, t: Ptr) -> R<i32> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    if !flies(m, owner)? && m.get_type(t)? != 1 {
        let (px, py) = (x(m, owner)?, y(m, owner)?);
        let (qx, qy) = box_point(m, px, py, t)?;
        store_aim(m, combat, qx, qy)?;
        return Ok(d2(px, py, qx, qy));
    }
    dist2(m, owner, t)
}

/// How close a moving unit must get to `t`: slightly under its attack range, adjusted for the target's size, and at
/// least 0x20.
pub fn reach(m: &mut impl Mem, mov: Ptr, t: Ptr) -> R<i32> {
    let owner = m.ptr(mov, 8, "mov+0x8 owner")?;
    let combat = combat_getter(m, owner)?;
    let mut r = attack_range(m, combat, Some(0), false)?.wrapping_sub(0x20);
    if m.u8(mov, 0x199, "mov+0x199 flying")? != 0 {
        let cap = m.ptr(mov, 0x178, "mov+0x178")?;
        if cap != 0 {
            r = r.min(width(m, cap)? << 8);
        } else if t != 0 && m.global_u8(0x5ad)? == 0 {
            r = r.wrapping_add((width(m, t)?.wrapping_sub(inset(m, t)?)).max(2) << 8);
        }
    }
    Ok(r.max(0x20))
}
