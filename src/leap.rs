//! Leaps and blast pushes: how a unit is thrown or jumps through the air, and what resets when it lands.
use super::fire_aim::set_length;
use super::forced_drop::forced_drop;
use super::idle_walk::logic_rand;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::{MoveCalls, atan2deg, clear_path, set_position};
use super::object::{combat_getter, movement_getter};
use super::range::in_range;
use super::step::{cooldown, is_siege};
use super::target_tests::dashing;
use super::trap_tick::snap_passable;
use super::vt::{x, y};

const SNAP_WINDOW: i32 = 0x800;

/// Pseudo-offset that reads a unit's housing space at its level.
pub const DATA_HOUSING: u64 = 0x10500;

fn pair(c: &mut impl MoveCalls, mov: Ptr, off: u64, what: &str) -> R<(i32, i32)> {
    Ok((c.i32(mov, off, what)?, c.i32(mov, off + 4, what)?))
}

fn set_pair(c: &mut impl MoveCalls, mov: Ptr, off: u64, v: (i32, i32), what: &str) -> R<()> {
    c.set_i32(mov, off, v.0, what)?;
    c.set_i32(mov, off + 4, v.1, what)
}

/// At the end of a leap each weapon's wind-up is cancelled, and a weapon flagged for it restarts its cooldown.
pub fn leap_end_wind_reset(c: &mut impl MoveCalls, combat: Ptr) -> R<()> {
    let n = c.i32(combat, 0x24, "combat+0x24 slots")?;
    for k in 0..n.max(0) as u64 {
        let s = combat + 4 * k;
        c.set_i32(s, 0x118, 0, "+0x118 wind (leap end)")?;
        if c.i32(s, 0x168, "combat+0x168 slot flag")? != 0 {
            let v = cooldown(c, combat)?;
            c.set_i32(s, 0x140, v, "+0x140 cooldown (leap end)")?;
        }
        c.set_i32(s, 0x168, 0, "+0x168 slot flag (leap end)")?;
    }
    c.write(combat + 0x280, 2, 0, "+0x280 (leap end)")
}

/// A victim within the housing limit (0 means any) and not on the impact point leaps `push` away from the impact over
/// `time` ms, or over `push` ms when `time` is 0.
pub fn blast_push(m: &mut impl Mem, obj: Ptr, at: (i32, i32), push: i32, time: i32, limit: i32) -> R<bool> {
    let mov = movement_getter(m, obj)?;
    if mov == 0 {
        return Ok(false);
    }
    if limit != 0 {
        let data = m.ptr(obj, 0x18, "obj+0x18 data")?;
        let level = m.i32(obj, 0x140, "obj+0x140 level")?;
        if m.level_word(data, DATA_HOUSING, level, "CharacterData HousingSpace")? as i32 > limit {
            return Ok(false);
        }
    }
    let (px, py) = (x(m, obj)?, y(m, obj)?);
    if (px, py) == at {
        return Ok(false);
    }
    let dir = set_length((px.wrapping_sub(at.0), py.wrapping_sub(at.1)), push);
    leap_start(m, mov, dir, if time != 0 { time } else { push }, false)
}

/// Refused during a leap unless forced, and for held units, siege machines, totems and dashing units.
pub fn leap_start(m: &mut impl Mem, mov: Ptr, dir: (i32, i32), t: i32, force: bool) -> R<bool> {
    if !leap_allowed(m, mov, force, false)? {
        return Ok(false);
    }
    set_leap(m, mov, dir, t, false)?;
    Ok(true)
}

/// The leap used by trap throws and released guardians. Held units are not exempt, and an end point on a closed subtile
/// snaps to open ground.
pub fn path_leap_start(c: &mut impl MoveCalls, mov: Ptr, dir: (i32, i32), t: i32, force: bool) -> R<bool> {
    if !leap_allowed(c, mov, force, true)? {
        return Ok(false);
    }
    let end = set_leap(c, mov, dir, t, true)?;
    if (dir != (0, 0) || c.global_u8(0x5ac)? != 0) && !c.passable(mov, end.0 >> 8, end.1 >> 8)? {
        let to = landing_snap(c, mov, end)?;
        set_pair(c, mov, 0x54, to, "mov+0x54 leap end (snap)")?;
    }
    clear_path(c, mov)?;
    Ok(true)
}

/// A leap that would end on closed ground lands on a nearby open corner picked with a random offset seeded from x + y,
/// or stays at the present position.
fn landing_snap(c: &mut impl MoveCalls, mov: Ptr, end: (i32, i32)) -> R<(i32, i32)> {
    let mut seed = end.0.wrapping_add(end.1) as u32;
    let rx = logic_rand(&mut seed, 0x200) - 0x100;
    let ry = logic_rand(&mut seed, 0x200) - 0x100;
    match snap_passable(c, end.0 + rx, end.1 + ry, SNAP_WINDOW)? {
        Some(p) => {
            set_pair(c, mov, 0x78, p, "mov+0x78 (landing snap)")?;
            Ok(p)
        }
        None => pair(c, mov, 0x70, "mov+0x70 position"),
    }
}

/// A leap from the owner's centre over `t` ms, facing along `dir`.
pub fn leap_out(c: &mut impl MoveCalls, mov: Ptr, dir: (i32, i32), t: i32) -> R<()> {
    c.write(mov + 0x69, 1, 1, "mov+0x69")?;
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let at = (x(c, owner)?, y(c, owner)?);
    set_pair(c, mov, 0x70, at, "mov+0x70 position")?;
    path_leap_start(c, mov, dir, t << 1, true)?;
    set_pair(c, mov, 0x5c, (t, t), "no mov+0x5c / +0x60 leap time of a path leap")?;
    let h = c.i32(mov, 0x6c, "mov+0x6c heading")?;
    c.set_i32(mov, 0x6c, if h > 0xb4 { h - 0xb4 } else { h + 0xb4 }, "no mov+0x6c heading of a path leap")
}

fn leap_allowed(m: &mut impl Mem, mov: Ptr, force: bool, path: bool) -> R<bool> {
    if m.u8(mov, 0x64, "mov+0x64 leap over")? != 0 || (m.i32(mov, 0x5c, "mov+0x5c leap remaining")? >= 1 && !force) {
        return Ok(false);
    }
    let pm = m.ptr(mov, 0x18, "mov+0x18 P owner")?;
    if pm == 0 || (!path && m.u8(pm, 0x19c, "mov+0x19c")? != 0 && m.i32(pm, 0x160, "mov+0x160")? > 0) {
        return Ok(false);
    }
    let owner = m.ptr(pm, 8, "mov+0x8 owner")?;
    if is_siege(m, owner)? {
        return Ok(false);
    }
    if m.get_type(owner)? == 1 {
        let data = m.ptr(owner, 0x18, "obj+0x18 data")?;
        if m.def_word(data, 0x233, "CharacterData+0x233 IsTotem")? != 0 {
            return Ok(false);
        }
    }
    Ok(!dashing(m, owner)?)
}

/// The leap words; returns the end.
fn set_leap(m: &mut impl Mem, mov: Ptr, dir: (i32, i32), t: i32, path: bool) -> R<(i32, i32)> {
    let pos = (m.i32(mov, 0x70, "mov+0x70 position")?, m.i32(mov, 0x74, "mov+0x74 position")?);
    let end = (pos.0.wrapping_add(dir.0), pos.1.wrapping_add(dir.1));
    m.set_i32(mov, 0x5c, t, "no mov+0x5c leap remaining word")?;
    m.set_i32(mov, 0x60, t, "no mov+0x60 leap time word")?;
    m.set_i32(mov, 0x4c, pos.0, "no mov+0x4c leap start word")?;
    m.set_i32(mov, 0x50, pos.1, "no mov+0x50 leap start word")?;
    m.set_i32(mov, 0x54, end.0, "no mov+0x54 leap end word")?;
    m.set_i32(mov, 0x58, end.1, "no mov+0x58 leap end word")?;
    m.write(mov + 0x64, 1, path as u64, "no mov+0x64 leap over word")?;
    if dir != (0, 0) {
        let a = atan2deg(dir);
        let h = if a > 0xb4 { a - 0xb4 } else { a + 0xb4 };
        m.set_i32(mov, 0x6c, h, "no mov+0x6c heading of a leap start")?;
    }
    Ok(end)
}

/// The position eases from start to end with the square of the remaining time. A ground unit that reaches a blocked
/// subtile stops there.
pub fn leap_step(c: &mut impl MoveCalls, mov: Ptr) -> R<()> {
    let t = c.i32(mov, 0x60, "mov+0x60 leap time")?;
    let rem = c.i32(mov, 0x5c, "mov+0x5c leap remaining")?.wrapping_sub(0x10);
    c.set_i32(mov, 0x5c, rem, "mov+0x5c leap remaining")?;
    let f = if t != 0 { rem.wrapping_mul(rem) / t } else { 0 };
    let (s, e) = (pair(c, mov, 0x4c, "mov+0x4c leap start")?, pair(c, mov, 0x54, "mov+0x54 leap end")?);
    let lerp = |a: i32, b: i32| if t != 0 { a.wrapping_mul(f).wrapping_add(b.wrapping_mul(t - f)) / t } else { 0 };
    let (x, y) = (lerp(s.0, e.0), lerp(s.1, e.1));
    let pm = c.ptr(mov, 0x18, "mov+0x18 P owner")?;
    let free = pm == 0 || c.u8(pm, 0x199, "mov+0x199 flying")? != 0 || c.u8(mov, 0x64, "mov+0x64 leap over")? != 0;
    if free || c.passable(mov, x >> 8, y >> 8)? {
        set_position(c, mov, x, y)?;
    } else {
        let at = pair(c, mov, 0x70, "mov+0x70 position")?;
        set_pair(c, mov, 0x54, at, "mov+0x54 leap end")?;
        set_pair(c, mov, 0x4c, at, "mov+0x4c leap start")?;
    }
    let owner = c.ptr(pm, 8, "mov+0x8 owner")?;
    let combat = combat_getter(c, owner)?;
    if combat == 0 {
        if c.i32(mov, 0x5c, "mov+0x5c leap remaining")? < 1 {
            c.set_i32(mov, 0x5c, 0, "mov+0x5c leap remaining")?;
            c.replan(pm)?;
            c.write(mov + 0x64, 2, 0, "mov+0x64 leap flags")?;
        }
        return Ok(());
    }
    let target = c.ptr(combat, 0x28, "combat+0x28 target")?;
    let mut keep = target == 0 || in_range(c, combat, target, 100)?;
    if c.i32(mov, 0x5c, "mov+0x5c leap remaining")? > 0 {
        return Ok(());
    }
    c.set_i32(mov, 0x5c, 0, "mov+0x5c leap remaining")?;
    if c.get_type(owner)? == 1 {
        if c.u8(combat, 0x4b8, "combat+0x4b8")? == 0 || c.i32(mov, 0x9c, "mov+0x9c path count")? < 1 {
            let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
            let pick_new = c.def_word(data, 0x290, "CharacterData+0x290 PickNewTargetAfterPushback")? != 0;
            if !pick_new && c.u8(mov, 0x65, "mov+0x65")? == 0 {
                keep |= c.i32(mov, 0xa0, "mov+0xa0 base speed")? > 0;
            }
            if pick_new || c.u8(mov, 0x65, "mov+0x65")? != 0 || !keep {
                forced_drop(c, combat, -1, false, false)?;
            }
        } else {
            return missing("unsupported leap-end path walk");
        }
        c.write(mov + 0x69, 1, 0, "mov+0x69")?;
    }
    c.replan(pm)?;
    leap_end_wind_reset(c, combat)?;
    c.write(mov + 0x64, 2, 0, "mov+0x64 leap flags")
}
