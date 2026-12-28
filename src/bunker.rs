//! The hidden troop container (such as the Clan Castle): its search for attackers and releasing one unit at a time.
use super::fire_aim::facing;
use super::trap_tick::snap_passable;
use super::forced_drop::forced_drop;
use super::leap::DATA_HOUSING;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::MoveCalls;
use super::object::{combat_getter, hitpoint_getter, hp_0_test, movement_getter};
use super::step::{DEF_SIEGE, active};
use super::target_tests::{cloaked, dashing};
use super::vt::{height, width, x, y};
use crate::client_trig::sin1024;

/// Per-level columns for a bunker's troops: what they can hit, the defensive variant and whether the unit carries
/// others.
const LEVEL_AIR: u64 = super::char_ctor::CHAR_LEVEL + 0x7f0;
const LEVEL_GROUND: u64 = super::char_ctor::CHAR_LEVEL + 0x7f4;
pub const DEFENSIVE_TROOP: u64 = 0x7f8;
pub const CARRIER: u64 = 0x7fc;
const JUMPER: u64 = 0x232;
const COUNTDOWN: u64 = 0x28;
const TEAM: u64 = 0x38;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub data: Ptr,
    pub level: i32,
    pub count: i32,
}

/// One released troop: what to build, where, and for which team.
#[derive(Clone, Copy, Debug)]
pub struct Release {
    pub data: Ptr,
    pub level: i32,
    pub variant: u32,
    pub at: (i32, i32),
    pub jump: bool,
    pub team: i32,
}

fn w32(c: &mut impl Mem, a: Ptr, v: i32) -> R<()> {
    c.write(a, 4, v as u32 as u64, "bunker word")
}

/// Bit 1 is a ground enemy in range and bit 2 an air one.
fn search(c: &mut impl Mem, owner: Ptr, team: i32, radius: i32, chars: &[Ptr]) -> R<u32> {
    let (ox, oy) = (x(c, owner)?, y(c, owner)?);
    let r2 = radius.wrapping_mul(radius) as u32;
    let mut found = 0;
    for &ch in chars {
        if c.u8(ch, 0x194, "char+0x194 burrowed")? != 0 && c.u8(ch, 0x195, "char+0x195")? == 0 {
            continue;
        }
        let (dx, dy) = (c.i32(ch, 0x20, "char+0x20 x")?.wrapping_sub(ox), c.i32(ch, 0x24, "char+0x24 y")?.wrapping_sub(oy));
        if (dx.wrapping_mul(dx) as u32).wrapping_add(dy.wrapping_mul(dy) as u32) >= r2 {
            continue;
        }
        let hp = hitpoint_getter(c, ch)?;
        if hp == 0 || c.i32(hp, 0x14, "hp+0x14 team")? == team || !hp_0_test(c, ch)? {
            continue;
        }
        let combat = combat_getter(c, ch)?;
        if combat != 0 && (c.i32(combat, 0x278, "combat+0x278")? > 0 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
            continue;
        }
        if cloaked(c, ch)? || dashing(c, ch)? || !active(c, ch)? {
            continue;
        }
        let data = c.ptr(ch, 0x18, "char+0x18 data")?;
        if c.def_word(data, 0x31b, "CharacterData +0x31b !DoesNotOpenCC")? == 0 {
            continue;
        }
        found |= if c.u8(ch, 0x190, "char+0x190 flying")? != 0 { 2 } else { 1 };
        if found == 3 {
            break;
        }
    }
    Ok(found)
}

/// The first slot that can release against the layers present. Sieges and out-of-range levels are skipped.
fn pick(c: &mut impl Mem, bk: Ptr, slots: &[Slot], ground: bool, air: bool) -> R<Option<usize>> {
    for (i, s) in slots.iter().enumerate() {
        if s.data == 0 || s.count < 1 {
            continue;
        }
        c.write(bk + 0x78, 1, 1, "bunker+0x78")?;
        if c.def_word(s.data, DEF_SIEGE, "CharacterData vt+0xc0 class")? != 0
            || c.def_word(s.data, 0xc8, "CharacterData +0xc8 level count")? as i32 <= s.level {
            continue;
        }
        let need = if !ground && air { Some(LEVEL_AIR) } else if ground && !air { Some(LEVEL_GROUND) } else { None };
        if let Some(col) = need
            && c.level_word(s.data, col, s.level, "CharacterData attack layer at level")? == 0 {
            continue;
        }
        return Ok(Some(i));
    }
    Ok(None)
}

/// The spawn spot: a defending building's (CC) cycles centre + (size·256 − 128) toward +x, −x, +y, −y (+0x30);
/// otherwise +0x44 along the owner's facing (no distance: its footprint), on the owner when that subtile is
/// blocked (+0x7a: on the owner, so the offset is not read), snapped within 0x400 when that is blocked too.
fn spot(c: &mut impl MoveCalls, bk: Ptr, owner: Ptr, team: i32, is_char: bool) -> R<(i32, i32)> {
    if team == 1 && !is_char {
        let n = c.i32(bk, 0x30, "bunker+0x30 corner")?;
        let s9 = if n & 1 == 0 { 1 } else { -1 };
        let s3 = if n & 2 != 0 { 0 } else { s9 };
        w32(c, bk + 0x30, if n < 3 { n + 1 } else { 0 })?;
        let (w, h) = (width(c, owner)?, height(c, owner)?);
        let sy = if n & 2 != 0 { s9 } else { 0 };
        return Ok((x(c, owner)? + (w * 0x100 - 0x80) * s3, y(c, owner)? + (h * 0x100 - 0x80) * sy));
    }
    let free = c.u8(bk, 0x7a, "bunker+0x7a")? != 0;
    let dist = c.i32(bk, 0x44, "bunker+0x44 BunkerSpawnDist")?;
    let (dx, dy) = if free {
        (0, 0)
    } else if dist < 1 {
        // An alliance portal counts as 1 by 1.
        let (w, h) = if c.get_type(owner)? == 5 { (1, 1) } else { (width(c, owner)?, height(c, owner)?) };
        (w * 0x200 - 0x80, h << 8)
    } else {
        let f = facing(c, owner)?;
        let s = |d: i32| sin1024(d.rem_euclid(360) as u32) as i32;
        (dist.wrapping_mul(s(f + 90)) >> 10, dist.wrapping_mul(s(f)) >> 10)
    };
    let (px, py) = (c.i32(owner, 0x20, "owner+0x20")?, c.i32(owner, 0x24, "owner+0x24")?);
    let (mut sx, mut sy) = (px + dx, py + dy);
    if !free && !c.passable(0, sx >> 8, sy >> 8)? {
        (sx, sy) = (px, py);
    }
    if !c.passable(0, sx >> 8, sy >> 8)? {
        return Ok(snap_passable(c, sx, sy, 0x400)?.unwrap_or((sx, sy)));
    }
    Ok((sx, sy))
}

/// Housing space at `level`, clamped to the levels the data has.
pub fn housing(c: &mut impl Mem, data: Ptr, level: i32) -> R<i32> {
    let n = c.def_word(data, 0xc8, "CharacterData +0xc8 level count")? as i32;
    let l = if level < 1 { 0 } else { level.min(n - 1) };
    Ok(c.level_word(data, DATA_HOUSING, l, "CharacterData HousingSpace")? as i32)
}

/// Selection sort ascending by housing, global id and level. The first of a tie wins.
pub fn unit_slot_sort(c: &mut impl Mem, units: &mut [(Slot, u32)]) -> R<()> {
    let mut keys = Vec::with_capacity(units.len());
    for (s, gid) in units.iter() {
        keys.push((housing(c, s.data, s.level.max(0))?, *gid as i32, s.level));
    }
    for i in 0..units.len() {
        let best = (i..units.len()).min_by_key(|&j| (keys[j], j)).unwrap_or(i);
        units.swap(i, best);
        keys.swap(i, best);
    }
    Ok(())
}

/// Sorts slots in the same order as `unit_slot_sort`.
pub fn slot_sort(c: &mut impl Mem, slots: &mut [Slot]) -> R<()> {
    let mut units = Vec::with_capacity(slots.len());
    for s in slots.iter() {
        units.push((*s, c.i32(s.data, 0x18, "CharacterData+0x18 GlobalID")? as u32));
    }
    unit_slot_sort(c, &mut units)?;
    for (s, u) in slots.iter_mut().zip(units) {
        *s = u.0;
    }
    Ok(())
}

/// The caller removes a unit from the released slot and builds the character. The first release sorts `slots`, and the
/// caller keeps that order.
pub fn bunker_tick(c: &mut impl MoveCalls, bk: Ptr, slots: &mut [Slot], chars: &[Ptr]) -> R<Option<Release>> {
    let owner = c.ptr(bk, 8, "bunker+8 owner")?;
    // The extra mode-specific step does not apply in an attack.
    if !hp_0_test(c, owner)? || slots.iter().all(|s| s.count < 1) || c.i32(bk, 0x3c, "bunker+0x3c mode")? == 1 {
        return Ok(None);
    }
    let is_char = c.get_type(owner)? == 1;
    let mut carrier = false;
    if is_char {
        if c.u8(owner, 0x194, "owner+0x194")? != 0 && c.u8(owner, 0x195, "owner+0x195")? == 0 {
            return Ok(None);
        }
        let od = c.ptr(owner, 0x18, "owner+0x18 data")?;
        carrier = c.def_word(od, CARRIER, "no CharacterData carrier word")? != 0;
    }
    let cd = c.i32(bk, COUNTDOWN, "bunker+0x28 countdown")?;
    if carrier || cd > 0 {
        return w32(c, bk + COUNTDOWN, cd - 64).map(|()| None);
    }
    let team = c.i32(bk, TEAM, "bunker+0x38 team")?;
    // an attacker's bunker releases at every expiry, both layers, without a search
    let found = if team == 1 {
        let radius = if is_char { 0x9600 } else { c.global_i32(0x110)? };
        search(c, owner, team, radius, chars)?
    } else {
        3
    };
    let mut out = None;
    if found == 0 {
        let hp = hitpoint_getter(c, owner)?;
        let (now, max) = (c.i32(hp, 0x20, "owner hp")?, c.i32(hp, 0x1c, "owner max hp")?);
        if (now as f32) < max as f32 * 0.5 {
            for s in slots.iter().filter(|s| s.data != 0) {
                if c.def_word(s.data, DEF_SIEGE, "CharacterData vt+0xc0 class")? == 0
                    && c.def_word(s.data, 0x319, "CharacterData +0x319")? != 0 {
                    return missing("unsupported half-HP release (data +0x319)");
                }
            }
        }
    } else {
        if c.u8(bk, 0x7b, "bunker+0x7b sorted")? == 0 {
            if slots.len() > 1 {
                slot_sort(c, slots)?;
            }
            c.write(bk + 0x7b, 1, 1, "bunker+0x7b")?;
        }
        if let Some(i) = pick(c, bk, slots, found & 1 != 0, found > 1)? {
            let s = slots[i];
            if is_char {
                let od = c.ptr(owner, 0x18, "owner+0x18 data")?;
                if c.def_word(od, 0x164, "CharacterData +0x164 SpawnAllianceTroopsWithBunkerTroops")? != 0 {
                    return missing("unsupported avatar Clan Castle share (data +0x164)");
                }
                if c.u8(owner, 0x18f, "owner+0x18f")? != 0 {
                    return missing("unsupported bunker release of an owner with +0x18f set");
                }
            }
            let defending = team == 1;
            let variant = if defending { c.def_word(s.data, DEFENSIVE_TROOP, "CharacterData DefensiveTroop")? as u32 } else { 0 };
            let at = spot(c, bk, owner, team, is_char)?;
            let jump = defending && c.global_u8(0xe1)? != 0;
            out = Some(Release { data: s.data, level: s.level, variant, at, jump, team });
        }
    }
    let reload = c.i32(bk, 0x34, "bunker+0x34")?;
    let next = if reload < 0 {
        match c.i32(bk, 0x2c, "bunker+0x2c interval")? {
            r if r >= 1 => r,
            _ => c.global_i32(0x108)?,
        }
    } else {
        cd + reload
    };
    w32(c, bk + COUNTDOWN, next - 64)?;
    Ok(out)
}

/// The leap test of a released character's data: IsJumper.
pub fn jumper(c: &mut impl Mem, data: Ptr) -> R<bool> {
    Ok(c.def_word(data, JUMPER, "CharacterData +0x232 IsJumper")? != 0)
}

/// Flyers and siege machines do not leap. A unit not already jumping is first forced to drop its target.
pub fn start_leap(c: &mut impl Mem, ch: Ptr, ms: i32) -> R<()> {
    leap_start(c, ch, ms).map(|_| ())
}

/// Like `start_leap`, but a fresh jump also records where it started.
pub fn start_leap_marked(c: &mut impl MoveCalls, ch: Ptr, ms: i32) -> R<()> {
    let Some(mov) = leap_start(c, ch, ms)? else {
        return Ok(());
    };
    let blocked = if c.u8(mov, 0x19a, "mov+0x19a no-clip")? == 0 {
        let (x, y) = (c.i32(mov, 0x70, "mov+0x70 position")?, c.i32(mov, 0x74, "mov+0x74 position")?);
        !c.passable(mov, x >> 8, y >> 8)?
    } else {
        false
    };
    c.write(mov + 0x19c, 1, blocked as u64, "mov+0x19c on blocked")
}

/// The movement when the jump is fresh (+0x160 < 1 before).
fn leap_start(c: &mut impl Mem, ch: Ptr, ms: i32) -> R<Option<Ptr>> {
    let mov = movement_getter(c, ch)?;
    if mov == 0 || c.u8(mov, 0x198, "mov+0x198")? != 0 || c.u8(mov, 0x199, "mov+0x199 flying")? != 0 {
        return Ok(None);
    }
    let data = c.ptr(ch, 0x18, "char+0x18 data")?;
    if c.def_word(data, DEF_SIEGE, "CharacterData siege (vt+0xd8)")? != 0 {
        return Ok(None);
    }
    let fresh = c.i32(mov, 0x160, "mov+0x160 jump time")? < 1;
    if fresh {
        let combat = combat_getter(c, ch)?;
        if combat != 0 {
            let wait = c.global_i32(0x668)?;
            forced_drop(c, combat, wait, false, false)?;
        }
    }
    w32(c, mov + 0x160, ms)?;
    Ok(fresh.then_some(mov))
}
