//! A building's defenders, such as the Defending Builder of a Builder's Hut, spawned one at a time. Saved defenders and
//! some special layouts are not implemented.
use super::bunker::start_leap;
use super::char_ctor::{Born, w32, w64};
use super::mem::{Mem, Ptr, R, missing};
use super::setup::building::BLD_LEVEL;

/// Offsets of the defender troop, level and count columns in building data.
const CHAR: u64 = 0x408;
const CHAR2: u64 = 0x410;
const LEVEL: u64 = 0x418;
const COUNT: u64 = 0x420;
const CLASS_WORKER: u64 = 0x370_0074;
const LEAP_MS: i32 = 3_600_000;
/// Match types whose defenders take no home waypoints when spawned.
const NO_WAYPOINTS: u32 = 0x8420;

/// `level` is zero based.
#[derive(Clone, Copy, Debug)]
pub struct Defenders {
    pub chars: [u32; 2],
    pub count: i32,
    pub lvl: i32,
}

/// None when the building has no defenders at its level.
pub fn defenders(c: &mut impl Mem, bld: Ptr) -> R<Option<Defenders>> {
    let data = c.ptr(bld, 0x18, "bld+0x18 data")?;
    let lvl = c.i32(bld, 0x158, "bld+0x158 level")?;
    let ch = c.level_word(data, BLD_LEVEL + CHAR, lvl, "BuildingData +0x408 DefenceTroopCharacter")? as u32;
    if ch == 0 {
        return Ok(None);
    }
    let ch2 = c.level_word(data, BLD_LEVEL + CHAR2, lvl, "BuildingData +0x410 DefenceTroopCharacter2")? as u32;
    let count = c.level_word(data, BLD_LEVEL + COUNT, lvl, "BuildingData +0x420 DefenceTroopCount")? as i32;
    let level = c.level_word(data, BLD_LEVEL + LEVEL, lvl, "BuildingData +0x418 DefenceTroopLevel")? as i32;
    Ok(Some(Defenders { chars: [ch, ch2], count, lvl: level - 1 }))
}

/// Whether the building can spawn now, apart from count and timer: it must be alive and, under one global setting, not
/// upgrading.
pub fn may_spawn(c: &mut impl Mem, bld: Ptr) -> R<bool> {
    let hp = c.ptr(bld, 0x48, "bld+0x48 hitpoint")?;
    if hp != 0 && c.i32(bld, 0x34, "bld+0x34 components")? >> 2 & 1 != 0 && c.i32(hp, 0x20, "hp+0x20")? < 1 {
        return Ok(false);
    }
    let upgrading = c.ptr(bld, 0x140, "bld+0x140 upgrade")? != 0 || c.i32(bld, 0x1ac, "bld+0x1ac")? > 0;
    if !upgrading {
        let comp = c.ptr(bld, 0xc0, "bld+0xc0 component 17")?;
        if comp == 0 || c.u8(bld, 0x36, "bld+0x36 component bits")? >> 1 & 1 == 0
            || (c.ptr(comp, 0x30, "comp17+0x30")? == 0 && c.i32(comp, 0x24, "comp17+0x24")? < 0) {
            return Ok(true);
        }
    }
    if c.global_u8(0x488)? == 0 {
        return Ok(true);
    }
    missing("no building vt+0xa0")
}

pub fn spawn_point(c: &mut impl Mem, bld: Ptr) -> R<(i32, i32)> {
    let data = c.ptr(bld, 0x18, "bld+0x18 data")?;
    let h = c.def_word(data, 0xb8, "BuildingData +0xb8 Height")? as i32;
    Ok((c.i32(bld, 0x20, "bld+0x20 x")?, c.i32(bld, 0x24, "bld+0x24 y")? + h * 0x100))
}

/// Finishes a placed defender: jump ability, hut link, search radius and no waypoints in wars.
pub fn spawned(c: &mut impl Mem, b: &Born, bld: Ptr, cdata: Ptr) -> R<()> {
    if c.global_u8(0xe1)? != 0 {
        start_leap(c, b.ch, LEAP_MS)?;
    }
    let bdata = c.ptr(bld, 0x18, "bld+0x18 data")?;
    if c.def_word(bdata, CLASS_WORKER, "BuildingClass +0x74 Worker")? != 0 {
        w64(c, b.combat + 0x4a0, bld)?;
        let level = c.ptr(b.ch, 0x8, "char+0x8 level")?;
        if c.ptr(level, 0x98, "level+0x98 owner map")? != 0 {
            return missing("no level+0x98 owner map (heap)");
        }
    }
    let r = c.def_word(cdata, 0x438, "CharacterData +0x438 MaxSearchRadiusForDefender")? as i32;
    let r = if r > 0 { r } else { c.global_i32(0x110)? };
    w32(c, b.combat + 0x90, r >> 9)?;
    let level = c.ptr(b.ch, 0x8, "char+0x8 level")?;
    let kind = c.i32(level, 0x270, "level+0x270 match type")? as u32;
    if kind < 16 && NO_WAYPOINTS >> kind & 1 != 0 {
        return Ok(());
    }
    missing("no home waypoints at the spawn")
}
