//! The weapon of a building such as a Town Hall or Spell Tower, chosen by layout and level, from which its combat
//! component is made.
use super::building::BLD_LEVEL;
use super::combat_load::LAYOUTS;
use crate::mem::{Mem, Ptr, R, missing};
use crate::range::level_index;
use serde_json::Value;

const UNLOCK: u64 = BLD_LEVEL + 0x540;
const WEAPON: u64 = BLD_LEVEL + 0x478;

/// The JSON key for the level's current layout.
fn layout_key(c: &mut impl Mem, bld: Ptr) -> R<String> {
    let level = c.ptr(bld, 0x8, "bld+0x8 level")?;
    let i = level_index(c, level)?;
    LAYOUTS.get(i as usize).map(|k| format!("attack_mode{k}_weapon")).ok_or(()).or_else(|_| missing("weapon layout index out of range"))
}

/// WeaponData GlobalID of building `bld` (data `data`, level index `lvl`, JSON `j`); 0: none.
pub fn weapon_for(c: &mut impl Mem, bld: Ptr, data: Ptr, lvl: i32, j: &Value) -> R<i64> {
    let key = layout_key(c, bld)?;
    let want = j[&key].as_i64().unwrap_or(0);
    if want != 0 {
        for i in 0..=lvl.max(0) {
            if c.level_word(data, UNLOCK, i, "BuildingData +0x540 UnlockWeaponMode")? == want {
                return Ok(want);
            }
        }
    }
    let first = c.level_word(data, UNLOCK, 0, "BuildingData +0x540 UnlockWeaponMode")?;
    if first != 0 {
        return Ok(first);
    }
    c.level_word(data, WEAPON, lvl, "BuildingData +0x478 Weapon")
}
