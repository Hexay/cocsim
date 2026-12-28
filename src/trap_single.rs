//! Single-target traps such as the Spring Trap: pick a victim, eject it if it fits the capacity, otherwise damage it
//! and throw nearby units.
use super::area_hit::AreaCalls;
use super::extra_health::chars_within;
use super::fire_aim::set_length;
use super::hit::{HP, hit};
use super::leap::{DATA_HOUSING, leap_start, path_leap_start};
use super::mem::{Ptr, R};
use super::mover::MoveCalls;
use super::object::{combat_getter, hitpoint_getter, hp_0_test, movement_getter};
use super::pierce_victim::eject;
use super::projectile_land::trap_damage;
use super::step::is_siege;
use super::target_tests::cloaked;
use super::trap_tick::centre;

pub trait TrapCalls: AreaCalls + MoveCalls {}
impl<T: AreaCalls + MoveCalls> TrapCalls for T {}

const DAMAGE: u64 = 0x1d0;
const AIR_TRIGGER: u64 = 0x1c8;
const GROUND_TRIGGER: u64 = 0x1c9;
const DAMAGE_RADIUS: u64 = 0x1d8;
const EJECT_FIRST: u64 = 0x1fd;
const EJECT_RADIUS: u64 = 0x200;
const EJECT_HOUSING: u64 = 0x208;
const MIN_HOUSING: u64 = 0x220;
const SPELL: u64 = 0x228;
const PROJECTILE: u64 = 0x270;
const PICK_RADIUS: u64 = 0x280;
const THROW: u64 = 0x2b4;
const THROW_RADIUS: u64 = 0x2b8;
const THROW_TIME: u64 = 0x2bc;
const HIGHEST: u64 = 0x2c4;
/// CharacterData+0x233 (IsTotem): never picked, ejected or thrown
pub(super) const TOTEM: u64 = 0x233;

fn word(c: &mut impl TrapCalls, d: Ptr, off: u64, tl: i32, what: &str) -> R<i32> {
    Ok(c.level_word(d, off, tl, what)? as i32)
}


/// l.105–132, after the branch tests of trap_hit.rs.
pub fn single_target(c: &mut impl TrapCalls, trap: Ptr, d: Ptr, tl: i32) -> R<()> {
    let t = pick(c, trap, d)?;
    if t == 0 {
        return Ok(());
    }
    let mut cap = word(c, d, EJECT_HOUSING, tl, "TrapData+0x208 EjectHousingLimit")?;
    if word(c, d, EJECT_FIRST, tl, "TrapData+0x1fd AttemptEjectBeforeDamage")? != 0
        && eject_test(c, trap, t, &mut cap)? {
        return Ok(());
    }
    let dmg = word(c, d, DAMAGE, tl, "TrapData+0x1d0 Damage")?;
    let dmg = trap_damage(c, trap, t, dmg)?;
    let hp = hitpoint_getter(c, t)?;
    let gid = c.i32(trap, 0x30, "obj+0x30 gid")?;
    hit(c, hp, dmg, gid, trap)?;
    if word(c, d, THROW, tl, "TrapData+0x2b4 RadialThrowDistance")? > 0 {
        radial_throw(c, trap, t)?;
    }
    Ok(())
}

/// A trap with an area, a projectile, a spell or an eject capacity sees cloaked units.
fn sees_cloaked(c: &mut impl TrapCalls, d: Ptr) -> R<bool> {
    Ok(word(c, d, DAMAGE_RADIUS, 0, "TrapData+0x1d8 DamageRadius")? >= 1
        || word(c, d, PROJECTILE, 0, "TrapData+0x270 Projectile")? != 0
        || c.def_word(d, SPELL, "TrapData+0x228 Spell")? != 0
        || word(c, d, EJECT_HOUSING, 0, "TrapData+0x208 EjectHousingLimit")? > 0)
}

/// Alive attacker, landed and spawned, no forced combat state (+0x278 / +0x4a0); a walker not mid-leap.
fn usable(c: &mut impl TrapCalls, ch: Ptr) -> R<bool> {
    if c.i32(ch, 0x144, "char+0x144 deploy delay")? >= 1 || c.i32(ch, 0x148, "char+0x148 spawn idle")? >= 1 {
        return Ok(false);
    }
    let combat = combat_getter(c, ch)?;
    if combat != 0 && (c.i32(combat, 0x278, "combat+0x278")? >= 1 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
        return Ok(false);
    }
    Ok(true)
}

fn walker_leaping(c: &mut impl TrapCalls, ch: Ptr) -> R<bool> {
    let mov = movement_getter(c, ch)?;
    Ok(mov != 0 && c.u8(ch, 0x190, "char+0x190 flying")? == 0 && c.u8(mov, 0x64, "mov+0x64 path leap")? != 0)
}

pub(super) fn housing(c: &mut impl TrapCalls, ch: Ptr) -> R<(Ptr, i32)> {
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    let lvl = c.i32(ch, 0x140, "char+0x140 level")?;
    Ok((data, c.level_word(data, DATA_HOUSING, lvl, "CharacterData HousingSpace")? as i32))
}

/// The nearest usable unit of at least `MinTriggerHousingLimit` (or a siege), or with `TargetHighestHousing` the first
/// of the largest.
fn pick(c: &mut impl TrapCalls, trap: Ptr, d: Ptr) -> R<Ptr> {
    let highest = word(c, d, HIGHEST, 0, "TrapData+0x2c4 TargetHighestHousing")? != 0;
    let min = word(c, d, MIN_HOUSING, 0, "TrapData+0x220 MinTriggerHousingLimit")?;
    let sees = sees_cloaked(c, d)?;
    let radius = word(c, d, PICK_RADIUS, 0, "TrapData+0x280 target range")?;
    let ground = word(c, d, GROUND_TRIGGER, 0, "TrapData+0x1c9 GroundTrigger")?;
    let mask = if word(c, d, AIR_TRIGGER, 0, "TrapData+0x1c8 AirTrigger")? != 0 { ground ^ 1 } else { ground << 1 };
    let (x, y) = centre(c, trap)?;
    let mut list = Vec::new();
    for ch in chars_within(c, (x, y), radius, mask)? {
        let (dx, dy) = (c.i32(ch, 0x20, "obj+0x20 x")?.wrapping_sub(x), c.i32(ch, 0x24, "obj+0x24 y")?.wrapping_sub(y));
        let d2 = (dx.wrapping_mul(dx) as u32).wrapping_add(dy.wrapping_mul(dy) as u32);
        list.push((d2, c.i32(ch, 0x30, "obj+0x30 gid")?, ch));
    }
    list.sort_unstable();
    let (mut best, mut best_h) = (0, 0);
    for (_, _, ch) in list {
        let hp = hitpoint_getter(c, ch)?;
        if hp == 0 || c.i32(hp, 0x14, "hp+0x14 team")? != 0 || c.hp_i32(hp, HP, "hp+0x20 hp")? <= 0
            || walker_leaping(c, ch)? {
            continue;
        }
        let (data, h) = housing(c, ch)?;
        if (h < min && !is_siege(c, ch)?) || (!sees && cloaked(c, ch)?) || !usable(c, ch)? {
            continue;
        }
        if c.def_word(data, TOTEM, "CharacterData+0x233 IsTotem")? != 0 {
            continue;
        }
        if !highest {
            return Ok(ch);
        }
        if h > best_h {
            (best, best_h) = (ch, h);
        }
    }
    Ok(best)
}

/// Ejects an attacker inside `EjectRadius` that fits the remaining capacity and uses up its housing. Flyers, heroes,
/// sieges, totems and leaping walkers are never ejected.
fn eject_test(c: &mut impl TrapCalls, trap: Ptr, ch: Ptr, cap: &mut i32) -> R<bool> {
    let hp = hitpoint_getter(c, ch)?;
    let (data, h) = housing(c, ch)?;
    if hp == 0 || c.i32(hp, 0x14, "hp+0x14 team")? != 0 || *cap < h || c.hp_i32(hp, HP, "hp+0x20 hp")? <= 0 {
        return Ok(false);
    }
    let (x, y) = centre(c, trap)?;
    let d = c.ptr(trap, 0x18, "trap+0x18 data")?;
    let r = word(c, d, EJECT_RADIUS, 0, "TrapData+0x200 EjectRadius")?;
    let (dx, dy) = (c.i32(ch, 0x20, "obj+0x20 x")?.wrapping_sub(x), c.i32(ch, 0x24, "obj+0x24 y")?.wrapping_sub(y));
    if dx.unsigned_abs() > r as u32 || dy.unsigned_abs() > r as u32 || walker_leaping(c, ch)? {
        return Ok(false);
    }
    let combat = combat_getter(c, ch)?;
    if combat != 0 && (c.i32(combat, 0x278, "combat+0x278")? >= 1 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
        return Ok(false);
    }
    let d2 = (dx.wrapping_mul(dx) as u32).wrapping_add(dy.wrapping_mul(dy) as u32);
    if c.def_word(data, TOTEM, "CharacterData+0x233 IsTotem")? != 0 || d2 >= r.wrapping_mul(r) as u32
        || !eject(c, ch, (0, 0))? {
        return Ok(false);
    }
    *cap -= h;
    Ok(true)
}

/// Throws every character within `RadialThrowRadius` of the trap.
pub fn throw_all(c: &mut impl TrapCalls, trap: Ptr) -> R<()> {
    let d = c.ptr(trap, 0x18, "trap+0x18 data")?;
    let r = word(c, d, THROW_RADIUS, 0, "TrapData+0x2b8 RadialThrowRadius")?;
    let at = centre(c, trap)?;
    for ch in chars_within(c, at, r, 0)? {
        radial_throw(c, trap, ch)?;
    }
    Ok(())
}

/// Makes a live, non-siege attacker in range leap away from the trap. Flyers and walkers differ in distance and time,
/// and `RadialThrowPushTimeOverride` replaces the time.
fn radial_throw(c: &mut impl TrapCalls, trap: Ptr, ch: Ptr) -> R<()> {
    let hp = hitpoint_getter(c, ch)?;
    let mov = movement_getter(c, ch)?;
    if hp == 0 || mov == 0 || c.i32(hp, 0x14, "hp+0x14 team")? != 0 || !usable(c, ch)? || !hp_0_test(c, ch)?
        || is_siege(c, ch)? || walker_leaping(c, ch)? {
        return Ok(());
    }
    let d = c.ptr(trap, 0x18, "trap+0x18 data")?;
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    if c.def_word(data, TOTEM, "CharacterData+0x233 IsTotem")? != 0 {
        return Ok(());
    }
    let (x, y) = centre(c, trap)?;
    let r = word(c, d, THROW_RADIUS, 0, "TrapData+0x2b8 RadialThrowRadius")?;
    let (dx, dy) = (c.i32(ch, 0x20, "obj+0x20 x")?.wrapping_sub(x), c.i32(ch, 0x24, "obj+0x24 y")?.wrapping_sub(y));
    let d2 = (dx.wrapping_mul(dx) as u32).wrapping_add(dy.wrapping_mul(dy) as u32);
    if dx.unsigned_abs() > r as u32 || dy.unsigned_abs() > r as u32 || d2 >= r.wrapping_mul(r) as u32 {
        return Ok(());
    }
    let flying = c.u8(ch, 0x190, "char+0x190 flying")? != 0;
    let pct = if r != 0 { (d2 as i32).max(0).unsigned_abs().isqrt() as i32 * 100 / r } else { 0 };
    let mut len = (word(c, d, THROW, 0, "TrapData+0x2b4 RadialThrowDistance")? << 9) / 100;
    if !flying {
        len = len * pct / 100;
    }
    let dir = set_length((dx, dy), len);
    let t = match word(c, d, THROW_TIME, 0, "TrapData+0x2bc RadialThrowPushTimeOverride")? {
        0 if flying => len,
        0 => (100 - pct) * 5 + 500,
        o => o,
    };
    if flying {
        leap_start(c, mov, dir, t, true)?;
    } else {
        path_leap_start(c, mov, dir, t, true)?;
    }
    c.write(mov + 0x65, 1, !flying as u64, "mov+0x65 thrown walker")
}
