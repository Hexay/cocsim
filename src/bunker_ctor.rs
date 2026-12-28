//! Sets up the troop container a character carries (`BunkerTroops`) and fills its slots.
use super::char_ctor::{Born, add_component, cdata, clevel, w8, w32, w64};
use super::mem::{ADDR_MASK, Mem, Ptr, R, missing};

const VT_BUNKER: u64 = 0x188c470;
const BUNKER: u64 = 7;
pub const ENTRIES: u64 = 0x7e4;
const COUNT: [u64; 2] = [0x7e0, 0x7dc];

/// The slots of a carrier that holds Clan Castle units are filled by the caller.
pub fn bunker_ctor(c: &mut impl Mem, b: &Born, data: Ptr, log: bool) -> R<()> {
    let bk = b.addr(b.ch + 0x38 + 8 * BUNKER)? & ADDR_MASK;
    if bk == 0 {
        return missing("bunker component without a recorded birth");
    }
    w64(c, bk, b.vt(VT_BUNKER))?;
    w64(c, bk + 8, b.ch)?;
    w8(c, bk + 0x10, 1)?;
    w64(c, bk + 0x18, b.addr(bk + 0x18)?)?;
    w32(c, bk + 0x34, -1)?;
    let dist = cdata(c, data, 0x160, "CharacterData +0x160 BunkerSpawnDist")? as i32;
    w32(c, bk + 0x44, dist)?;
    let idle = cdata(c, data, 0x240, "CharacterData +0x240 SpawnIdle")? as i32;
    let search = c.global_i32(0x108)?;
    w32(c, bk + 0x28, search + idle)?;
    if log {
        w8(c, bk + 0x79, 1)?;
    }
    add_component(c, b.ch, bk, BUNKER)
}

/// Returns (slot level, count) per entry. A secondary troop takes the carrier's level, capped to its own, and others
/// the player's level.
pub fn bunker_set_level(c: &mut impl Mem, ch: Ptr, data: Ptr, troops: &[(Ptr, Option<i32>)]) -> R<Vec<(i32, i32)>> {
    let bk = c.ptr(ch, 0x38 + 8 * BUNKER, "char+0x70 bunker")?;
    let lvl = c.i32(ch, 0x140, "char+0x140 level")?;
    if cdata(c, data, ENTRIES, "CharacterData BunkerTroops entries")? != troops.len() as i64 || troops.len() > COUNT.len() {
        return missing("no BunkerTroops entries");
    }
    w32(c, bk + 0x20, 500)?;
    let mut slots = Vec::new();
    for (&(troop, avatar), &count) in troops.iter().zip(&COUNT) {
        let n = clevel(c, data, count, lvl, "CharacterData BunkerTroopCount")? as i32;
        let level = if cdata(c, troop, 0x125, "BunkerTroops +0x125 IsSecondaryTroop")? != 0 {
            lvl.min(cdata(c, troop, 0xc8, "BunkerTroops +0xc8 level count")? as i32 - 1)
        } else if let Some(l) = avatar {
            l
        } else {
            return missing("no avatar unit level of a bunker troop");
        };
        slots.push((level, n.max(0)));
    }
    w8(c, bk + 0x7b, 1)?;
    let over = cdata(c, data, 0x138, "CharacterData +0x138 BunkerDegenerationTime")? as i32;
    w32(c, bk + 0x2c, over / (slots.iter().map(|s| s.1).sum::<i32>() + 1))?;
    Ok(slots)
}

/// The bunker component of `ch`, if any (component bit 7).
pub fn bunker_of(c: &mut impl Mem, ch: Ptr) -> R<Ptr> {
    if c.i32(ch, 0x34, "obj+0x34 component mask")? >> BUNKER & 1 == 0 {
        return Ok(0);
    }
    c.ptr(ch, 0x38 + 8 * BUNKER, "char+0x70 bunker")
}
