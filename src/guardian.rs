//! The guardian housing of a Town Hall 18: its clock, the wake test and the release of the guardian.
use super::area_hit::AreaCalls;
use super::bunker::start_leap;
use super::char_ctor::{Born, MOVEMENT, add_component, cdata, movement_ctor, w32, w64};
use super::combat_tick::frozen;
use super::grid::characters;
use super::hero_flag_reveal::len2_saturated;
use super::leap::leap_out;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::{MoveCalls, atan2deg};
use super::object::{combat_getter, hitpoint_getter, hp_0_test, modifier_lookup};
use super::memory::Overlay;
use super::target_tests::{cloaked, dashing, hits_both_layers, sees_cloaked};
use super::vt::{flies, x, y};
use crate::client_trig::sin1024;

pub const T_GUARDIAN: u64 = 23;
pub const GID_BASE: u32 = 107_000_000;
/// The component's words; the lists are pointers to arrays of `COUNT` entries, `POINTS` to the patrol list.
pub const OWNER: u64 = 8;
pub const CHARS: u64 = 0x18;
pub const COUNT: u64 = 0x24;
pub const FLAGS: u64 = 0x28;
pub const POINTS: u64 = 0x38;
pub const ALL_OUT: u64 = 0x40;
pub const CLOCK: u64 = 0x44;
pub const AIR: u64 = 0x48;
pub const GROUND: u64 = 0x49;
/// past the client's 0x70 bytes: the layout's guardian, its level index and the next character id at the release (the
/// movement's place in component list 4)
pub const GID: u64 = 0x70;
pub const LVL: u64 = 0x74;
pub const NEXT_AT: u64 = 0x78;
pub const LEN: usize = 0x80;

const RELEASE_LEAP_MS: i32 = 3_600_000;
const ROW_LEVEL: u64 = 0x1000;
const ROW_STEP: u64 = 0x20;

/// A GuardianData level.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub character: u32,
    pub character_lvl: i32,
    pub amount: i32,
    pub activation: i32,
    pub leap_ms: i32,
    pub leap: i32,
    pub patrol: i32,
}

fn scalar(overlay: &Overlay, gid: u32, off: u64) -> Option<i64> {
    overlay.bdata.get(&gid)?.get(&off).copied()
}

pub fn default_guardian(overlay: &Overlay) -> Option<u32> {
    (GID_BASE..).take_while(|g| overlay.bdata.contains_key(g)).find(|&g| scalar(overlay, g, 0xc0) == Some(1))
}

/// A guardian that is in the table and not Deprecated (+0x68).
pub fn available(overlay: &Overlay, gid: u32) -> bool {
    scalar(overlay, gid, 0x68) == Some(0)
}

pub fn row(overlay: &Overlay, gid: u32, lvl: i32) -> R<Row> {
    let word = |k: u64| scalar(overlay, gid, ROW_LEVEL + ROW_STEP * lvl as u64 + k).map(|v| v as i32);
    let get = || {
        Some(Row { character: word(0)? as u32, character_lvl: word(4)?, amount: word(8)?, activation: word(0xc)?,
                   leap_ms: word(0x10)?, leap: word(0x14)?, patrol: scalar(overlay, gid, 0xbc)? as i32 })
    };
    match get().filter(|_| lvl >= 0) {
        Some(r) => Ok(r),
        None => missing(format!("GuardianData {gid} level index {lvl}")),
    }
}

/// The k-th character of the component (0: none).
pub fn character(c: &mut impl Mem, comp: Ptr, k: i32) -> R<Ptr> {
    let list = c.ptr(comp, CHARS, "guardian+0x18 characters")?;
    c.ptr(list, 8 * k as u64, "guardian character")
}

/// Returns true on the ticks that test for attackers, staggered by object id.
pub fn clock(c: &mut impl Mem, comp: Ptr) -> R<bool> {
    if c.u8(comp, ALL_OUT, "guardian+0x40 all released")? != 0 {
        return Ok(false);
    }
    let modulo = c.global_i32(0x738)?;
    if modulo < 1 {
        return Ok(true);
    }
    let mut n = c.i32(comp, CLOCK, "guardian+0x44 clock")?;
    if n == -1 {
        let bld = c.ptr(comp, OWNER, "guardian+0x8 owner")?;
        let gid = c.i32(bld, 0x30, "obj+0x30 gid")?;
        if gid == 0 {
            return Ok(false);
        }
        n = gid % modulo;
    }
    n += 1;
    let due = n % modulo == 0;
    w32(c, comp + CLOCK, if due { 0 } else { n })?;
    Ok(due)
}

/// Living enemies that can wake a guardian. Cloaked ones count only if the guardian can see them.
fn wakes(c: &mut impl Mem, o: Ptr, team: i32, sees: bool) -> R<bool> {
    let hp = hitpoint_getter(c, o)?;
    if hp == 0 || c.i32(hp, 0x14, "hp+0x14 team")? == team || !hp_0_test(c, o)? {
        return Ok(false);
    }
    let combat = combat_getter(c, o)?;
    if combat != 0 && (c.i32(combat, 0x278, "combat+0x278")? > 0 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
        return Ok(false);
    }
    Ok((sees || !cloaked(c, o)?) && !dashing(c, o)?)
}

/// Returns the direction to leap toward the nearest valid attacker, 0 for a destroyed building, or None without a
/// target.
pub fn wake(c: &mut impl AreaCalls, comp: Ptr, radius: i32) -> R<Option<i32>> {
    let n = c.i32(comp, COUNT, "guardian+0x24 count")?;
    if n == 0 {
        return Ok(None);
    }
    let bld = c.ptr(comp, OWNER, "guardian+0x8 owner")?;
    if !hp_0_test(c, bld)? {
        return Ok(Some(0));
    }
    let mut sees = false;
    for k in 0..n {
        let ch = character(c, comp, k)?;
        let mods = if ch == 0 { 0 } else { modifier_lookup(c, ch)? };
        sees |= mods != 0 && sees_cloaked(c, mods)?;
    }
    let hp = hitpoint_getter(c, bld)?;
    let team = c.i32(hp, 0x14, "hp+0x14 team")?;
    let at = (x(c, bld)?, y(c, bld)?);
    let mut best: Option<(i32, (i32, i32))> = None;
    for o in characters(c, at, radius)? {
        if !wakes(c, o, team, sees)? {
            continue;
        }
        let layer = if flies(c, o)? { AIR } else { GROUND };
        if c.u8(comp, layer, "guardian+0x48 / +0x49 layers")? == 0 && !hits_both_layers(c, o)? {
            continue;
        }
        let p = (c.i32(o, 0x20, "obj+0x20 x")?, c.i32(o, 0x24, "obj+0x24 y")?);
        let d = len2_saturated(p, at);
        if best.is_none_or(|b| d < b.0) {
            best = Some((d, p));
        }
    }
    Ok(best.map(|(_, p)| atan2deg((p.0 - at.0, p.1 - at.1)).max(0)))
}

/// Guardians still inside that are neither frozen nor stunned.
pub fn ready(c: &mut impl MoveCalls, comp: Ptr) -> R<Vec<Ptr>> {
    let flags = c.ptr(comp, FLAGS, "guardian+0x28 released")?;
    let (mut out, mut all) = (Vec::new(), true);
    for k in 0..c.i32(comp, COUNT, "guardian+0x24 count")? {
        let ch = character(c, comp, k)?;
        if ch == 0 || c.u8(flags, k as u64, "guardian released flag")? != 0 {
            continue;
        }
        if frozen(c, ch)? {
            all = false;
        } else {
            c.write(flags + k as u64, 1, 1, "guardian released flag")?;
            out.push(ch);
        }
    }
    c.write(comp + ALL_OUT, 1, all as u64, "guardian+0x40 all released")?;
    Ok(out)
}

/// The released guardian follows its building and leaps toward `angle`.
pub fn release(c: &mut impl MoveCalls, b: &Born, comp: Ptr, angle: i32, r: &Row) -> R<()> {
    let data = c.ptr(b.ch, 0x18, "char+0x18 data")?;
    let under = cdata(c, data, 0x292, "CharacterData +0x292 IsUnderground")? != 0;
    movement_ctor(c, b, data, under)?;
    let bld = c.ptr(comp, OWNER, "guardian+0x8 owner")?;
    w64(c, b.mov + 0x168, bld)?;
    add_component(c, b.ch, b.mov, MOVEMENT)?;
    let combat = combat_getter(c, b.ch)?;
    w32(c, combat + 0x278, 0)?;
    let search = cdata(c, data, 0x438, "CharacterData +0x438 MaxSearchRadiusForDefender")? as i32;
    w32(c, combat + 0x90, search / 512)?;
    start_leap(c, b.ch, RELEASE_LEAP_MS)?;
    let side = |a: i32| (sin1024(a as u32) as i32).wrapping_mul(r.leap) / 1024;
    leap_out(c, b.mov, (side(angle + 90), side(angle)), r.leap_ms)
}

pub fn patrol_list(c: &mut impl Mem, bld: Ptr) -> R<Ptr> {
    let comp = c.ptr(bld, 0x38 + 8 * T_GUARDIAN, "bld guardian slot")?;
    c.ptr(comp, POINTS, "guardian+0x38 patrol points")
}
