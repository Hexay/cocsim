//! Aiming for a fired attack: which projectile is used, where each shot goes and how far piercing shots reach.
use super::ability::{immunity_check, penetrating_range};
use super::ability_projectile::ability_projectile;
use super::gather_key::len2;
use super::idle_walk::logic_rand;
use super::mem::{Mem, Ptr, R, missing};
use super::object::{hitpoint_getter, modifier_lookup, movement_getter};
use super::range::attack_range;
use super::tick_calls::TickCalls;
use super::vt::{inset, width, x, y};
use super::zone::zone_modifier;
use crate::client_trig::sin1024;

pub const AIM: u64 = 0xa8;
const RNG: u64 = 0x26c;

/// ProjectileData words fire reads for the combat component.
#[derive(Clone, Copy)]
pub struct Projectile {
    /// +0x92: !DontTrackTarget
    pub tracks: bool,
    /// +0xbc TargetPosRandomRadius
    pub spread: i32,
    /// +0xe7 PullTarget
    pub pull: bool,
    /// the ProjectileData's GlobalID (0 = not served)
    pub gid: u32,
    /// this shot's hit spread draw (`shot_aim`), (0, 0) until drawn
    pub drawn: (i32, i32),
}

/// A projectile list with its variants by target max HP and, for abilities, by target type.
pub struct Projectiles {
    pub list: Vec<Option<Projectile>>,
    pub hp_steps: Vec<i32>,
    pub by_type: Vec<i32>,
}

/// Returns None for a melee attack.
pub fn projectile_pick(c: &mut impl TickCalls, combat: Ptr, t: Ptr, alt: bool) -> R<Option<Projectile>> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 9)? {
        return ability_projectile(c, mods, t);
    }
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let p = c.projectiles(data, alt)?;
    let k = variant(c, t, &p)?;
    Ok(p.list.get(k).copied().flatten())
}

/// Picks the first HP step above the target's max HP, else the last variant.
fn variant(m: &mut impl Mem, t: Ptr, p: &Projectiles) -> R<usize> {
    if t == 0 {
        return Ok(0);
    }
    let hp = hitpoint_getter(m, t)?;
    if hp == 0 {
        return Ok(0);
    }
    let n = p.hp_steps.len();
    let max = m.i32(hp, 0x1c, "hitpoint+0x1c max hp")?;
    Ok(p.hp_steps.iter().take(n.min(p.list.len())).position(|&s| max < s.wrapping_mul(100)).unwrap_or(n))
}

/// Scales `v` to length `len`. A zero vector is left as is.
pub fn set_length(v: (i32, i32), len: i32) -> (i32, i32) {
    let sq = len2(v.0, v.1);
    let l = if sq == i32::MAX { 0xffff } else { crate::geom::isqrt(sq as i64) as i32 };
    if l == 0 { v } else { (v.0.wrapping_mul(len) / l, v.1.wrapping_mul(len) / l) }
}

pub fn rotate(v: (i32, i32), deg: i32) -> (i32, i32) {
    let (s, co) = (sin1024(deg.rem_euclid(360) as u32) as i32, sin1024((deg + 90).rem_euclid(360) as u32) as i32);
    (co.wrapping_mul(v.0).wrapping_sub(s.wrapping_mul(v.1)) / 1024, s.wrapping_mul(v.0).wrapping_add(co.wrapping_mul(v.1)) / 1024)
}

/// A building faces the way its turret does, a character the way it walks.
pub fn facing(m: &mut impl Mem, obj: Ptr) -> R<i32> {
    if m.get_type(obj)? == 0 {
        return Ok(m.i32(obj, 0x15c, "building+0x15c turret angle")? / 1000);
    }
    let mov = movement_getter(m, obj)?;
    if mov == 0 {
        return missing("facing of a character without movement");
    }
    m.i32(mov, 0x6c, "mov+0x6c heading")
}

fn set_aim(c: &mut impl Mem, combat: Ptr, v: (i32, i32)) -> R<()> {
    c.set_i32(combat, AIM, v.0, "+0xa8 aim x (fire)")?;
    c.set_i32(combat, AIM + 4, v.1, "+0xac aim y (fire)")
}

/// The vector from the target's centre toward the shooter, shortened to the building's footprint.
fn ground_aim(c: &mut impl Mem, combat: Ptr, owner: Ptr, t: Ptr) -> R<()> {
    let v = (x(c, owner)?.wrapping_sub(x(c, t)?), y(c, owner)?.wrapping_sub(y(c, t)?));
    let l = width(c, t)?.wrapping_sub(inset(c, t)?).wrapping_mul(0x100).wrapping_sub(0x100);
    let v = if l.wrapping_mul(l) < len2(v.0, v.1) { set_length(v, l) } else { v };
    set_aim(c, combat, v)
}

/// Aims shot number `shot`. A non-piercing shot returns its random offset from the target centre.
pub fn shot_aim(c: &mut impl TickCalls, combat: Ptr, t: Ptr, p: Projectile, shot: i32) -> R<(i32, i32)> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if t == 0 && (c.i32(combat, 0x38c, "combat+0x38c group count")? > 0 || c.i32(combat, 0x168, "combat+0x168 burst")? >= 1) {
        return Ok((0, 0));
    }
    let self_aoe = c.u8(data, 0xdb, "data+0xdb SelfAsAoeCenter")? != 0;
    if self_aoe && c.u8(data, 0xdf, "data+0xdf CanAttackWhileMoving")? != 0 {
        return Ok((0, 0));
    }
    let mods = modifier_lookup(c, owner)?;
    if t == 0 && !(mods != 0 && super::ability::fixed_targeting(c, mods)?) {
        return Ok((0, 0));
    }
    let wave = c.i32(data, 0x128, "data+0x128 ShockwavePushStrength")?;
    let pen = mods != 0 && immunity_check(c, mods, 0x30)?;
    if wave == 0 && !pen && c.u8(data, 0xdc, "data+0xdc PenetratingProjectile")? == 0 {
        if self_aoe || p.tracks {
            return Ok((0, 0));
        }
        if t == 0 {
            return missing("fire: ground point of a null target");
        }
        if p.spread != 0 {
            let first_dummy = shot == 0 && c.i32(data, 0x1dc, "data+0x1dc DummyProjectileCount")? >= 1;
            return draw(c, combat, if first_dummy { 0 } else { p.spread });
        }
        if c.get_type(t)? == 0 {
            ground_aim(c, combat, owner, t)?;
        }
        return Ok((0, 0));
    }
    let r = reach(c, combat, pen)?;
    let live = t != 0 && {
        let hp = hitpoint_getter(c, t)?;
        hp != 0 && c.i32(hp, 0x20, "hitpoint+0x20 hp")? >= 1
    };
    let v = if c.get_type(owner)? == 0 || !live {
        rotate((r, 0), facing(c, owner)?)
    } else {
        set_length((x(c, t)?.wrapping_sub(x(c, owner)?), y(c, t)?.wrapping_sub(y(c, owner)?)), r)
    };
    if p.spread != 0 && (shot != 0 || c.i32(data, 0x1dc, "data+0x1dc DummyProjectileCount")? == 0) {
        let d = draw(c, combat, p.spread)?;
        set_aim(c, combat, set_length((v.0.wrapping_add(d.0), v.1.wrapping_add(d.1)), r))?;
    } else {
        set_aim(c, combat, v)?;
    }
    Ok((0, 0))
}

/// How far a piercing or wave shot reaches.
pub fn reach(c: &mut impl Mem, combat: Ptr, pen: bool) -> R<i32> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    let extra = if pen {
        let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
        let mods = modifier_lookup(c, owner)?;
        penetrating_range(c, mods)?
    } else {
        c.i32(data, 0x1c8, "data+0x1c8 PenetratingExtraRange")?
    };
    Ok(attack_range(c, combat, None, false)?.wrapping_add(0x100).wrapping_add(extra))
}

/// Two random draws, each from -r to r.
fn draw(c: &mut impl Mem, combat: Ptr, r: i32) -> R<(i32, i32)> {
    let mut s = c.i32(combat, RNG, "combat+0x26c LogicRandom")? as u32;
    let a = logic_rand(&mut s, r << 1);
    let b = logic_rand(&mut s, r << 1);
    c.set_i32(combat, RNG, s as i32, "+0x26c LogicRandom (hit spread)")?;
    Ok((a - r, b - r))
}

pub fn zone_aim(c: &mut impl TickCalls, combat: Ptr, t: Ptr) -> R<i32> {
    let (x, y) = (x(c, t)?, y(c, t)?);
    zone_modifier(c, x, y, combat + AIM, "+0xa8 aim (fire zone)").map(|(_, pct)| pct)
}
