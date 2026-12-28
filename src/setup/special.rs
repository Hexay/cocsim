//! Gives buildings such as the Revenge Tower and Spiky Tower their special abilities at load.
use super::Setup;
use super::building::{BLD_LEVEL, BUILDING};
use super::station::place_abilities;
use crate::run::station::{Entry, Station};
use crate::mem::{Mem, Ptr, R};
use serde_json::Value;

const COUNT: u64 = BLD_LEVEL + 0x5b0;
/// pseudo columns: entry i's SpecialAbilityData GlobalID and level index
const GIDS: u64 = 0x12200;
const LEVELS: u64 = 0x12220;
/// MiniLevelData +0x100 per mini level: its count and entries
const BUFF_COUNT: u64 = 0x12100;
const BUFFS: u64 = 0x12110;
const SPARE_INDEX: usize = 0x100;

/// How many special abilities the level has.
pub(super) fn count(c: &mut impl Mem, data: Ptr, lvl: i32) -> R<i32> {
    Ok(c.level_word(data, COUNT, lvl, "BuildingData +0x5b0 SpecialAbilities")? as i32)
}

/// (GlobalID, level index) of each ability of building `bld`, in creation order. The client also caps a buffed index at
/// the ability's +0x70: no shipped row passes its last level.
pub fn entries(c: &mut impl Mem, bld: Ptr) -> R<Vec<(u32, i32)>> {
    let data = c.ptr(bld, 0x18, "bld+0x18 data")?;
    let lvl = c.i32(bld, 0x158, "bld+0x158 level")?;
    let mini = c.i32(bld, 0x22c, "bld+0x22c mini level")?;
    let buffs = if mini < 0 { 0 } else { c.level_word(data, BUFF_COUNT, mini, "MiniLevelData +0x100 count")? as u64 };
    (0..count(c, data, lvl)?.max(0) as u64).map(|i| {
        let gid = c.level_word(data, GIDS + i, lvl, "BuildingData +0x5b0 ability")? as u32;
        let base = c.level_word(data, LEVELS + i, lvl, "BuildingData +0x5c0 ability level")? as i32;
        let buff = if i < buffs { c.level_word(data, BUFFS + i, mini, "MiniLevelData +0x100 buff")? as i32 } else { 0 };
        Ok((gid, base + buff))
    }).collect()
}

pub fn load_specials(s: &mut Setup, replay: &Value) {
    let blds: Vec<Ptr> = s.img.objs.iter().filter(|(_, o)| o.pool == BUILDING).map(|(a, _)| *a).collect();
    for (k, b) in blds.into_iter().enumerate() {
        let mut found = (0, Vec::new());
        s.stage("building abilities", |c| {
            found = (c.i32(b, 0x30, "obj+0x30 gid")? as u32, entries(c, b)?);
            Ok(())
        });
        let mut abilities: Vec<Entry> = found.1.iter().map(|&(gid, level)| {
            Entry { gid, level, game: false, data: 0, row: 0, extras: Vec::new() }
        }).collect();
        abilities.extend(super::variant::load_variant(s, b, found.0, replay));
        if abilities.is_empty() {
            continue;
        }
        place_abilities(s, SPARE_INDEX + k, Station { gid: found.0, abilities });
    }
}
