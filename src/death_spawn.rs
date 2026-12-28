//! A dying character's secondary troops, and the one-time evolution into another character.
use super::char_ctor::{cdata, clevel};
use super::check_spawning::{Args, Kid, check_spawning};
use super::mem::{Ptr, R, missing};
use super::mover::MoveCalls;
use super::split::inherit_of;
use std::collections::HashMap;

/// Not a game data column: the global id of the `SecondaryTroop`.
const SECONDARY_GID: u64 = 0x804;
/// Per level: EvolveToCharacter, served as its GlobalID (birth_data.py EVOLVE).
pub const EVOLVE: u64 = 0x330;

/// Evolves a character once into its evolved form, which keeps the parent's heading. The parent is then removed.
pub fn evolve(c: &mut impl MoveCalls, ch: Ptr, datas: &HashMap<u32, Ptr>) -> R<Vec<Kid>> {
    if c.u8(ch, 0x192, "char+0x192 evolved")? != 0 {
        return Ok(Vec::new());
    }
    let (data, lvl) = (c.ptr(ch, 0x18, "char+0x18 data")?, c.i32(ch, 0x140, "char+0x140 level")?);
    let gid = clevel(c, data, EVOLVE, lvl, "CharacterData+0x330 EvolveToCharacter")? as u32;
    let Some(&kd) = datas.get(&gid) else { return missing(format!("EvolveToCharacter CharacterData {gid} (no head)")) };
    let (x, y) = (c.i32(ch, 0x20, "char+0x20 x")?, c.i32(ch, 0x24, "char+0x24 y")?);
    let a = Args { troop: Some((kd, gid)), count: 0, level: 0, x, y, pattern: 0, r: -1, team: -1, given: None, avatar: false };
    let mut kids = check_spawning(c, ch, &a, None, None)?;
    let mov = super::object::movement_getter(c, ch)?;
    let face = if mov == 0 { None } else { Some(c.i32(mov, 0x6c, "mov+0x6c heading")?) };
    kids.iter_mut().for_each(|k| k.face = face);
    c.write(ch + 0x192, 1, 1, "char+0x192 evolved")?;
    Ok(kids)
}

/// The SecondaryTroop (data, gid) of CharacterData `data`, if set; `datas`: CharacterData address by gid.
pub fn secondary_of(c: &mut impl MoveCalls, data: Ptr, datas: &HashMap<u32, Ptr>) -> R<Option<(Ptr, u32)>> {
    if cdata(c, data, 0x118, "CharacterData+0x118 SecondaryTroop")? == 0 {
        return Ok(None);
    }
    let gid = cdata(c, data, SECONDARY_GID, "CharacterData SecondaryTroop gid")? as u32;
    match datas.get(&gid) {
        Some(&kd) => Ok(Some((kd, gid))),
        None => missing(format!("SecondaryTroop CharacterData {gid} (no head)")),
    }
}

/// Returns no children for a character without a secondary troop.
pub fn death_spawn(c: &mut impl MoveCalls, ch: Ptr, datas: &HashMap<u32, Ptr>) -> R<Vec<Kid>> {
    let data = c.ptr(ch, 0x18, "char+0x18 data")?;
    let Some((kd, gid)) = secondary_of(c, data, datas)? else { return Ok(Vec::new()) };
    if c.u8(ch, 0x18c, "char+0x18c ejected")? != 0
        && cdata(c, data, 0x124, "CharacterData+0x124 DontSpawnSecondaryWhenEjected")? != 0 {
        return Ok(Vec::new());
    }
    let lvl = c.i32(ch, 0x140, "char+0x140 level")?;
    if clevel(c, data, EVOLVE, lvl, "CharacterData+0x330 EvolveToCharacter")? != 0 {
        return evolve(c, ch, datas);
    }
    let inherit = inherit_of(c, kd, ch)?;
    if inherit.is_some_and(|i| i.pct <= 0) {
        return Ok(Vec::new());
    }
    let (x, y) = (c.i32(ch, 0x20, "char+0x20 x")?, c.i32(ch, 0x24, "char+0x24 y")?);
    let a = Args { troop: None, count: 0, level: 0, x, y, pattern: 0, r: -1, team: -1, given: None, avatar: false };
    let mut kids = check_spawning(c, ch, &a, Some((kd, gid)), None)?;
    // I: the child checkSpawning returns is its last
    if let Some(k) = kids.last_mut() {
        k.inherit = inherit;
    }
    Ok(kids)
}
