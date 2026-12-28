//! The target class of an object, tested against targeting and spell immunity masks.
use super::mem::{Mem, Ptr, R};
use super::step::DEF_SIEGE;
use super::target_tests::{is_hero, is_wall};

/// Pseudo offsets for Town Hall class, Builder Hall class and a non-empty storage list.
pub const DEF_CLASS_72: u64 = 0x370_0072;
pub const DEF_CLASS_73: u64 = 0x370_0073;
pub const DEF_STORAGE: u64 = 0x2f8_0000;
/// Set for a building that stores Gold, Elixir or Dark Elixir.
pub const DEF_STORAGE_MAIN: u64 = 0x2f8_0001;

pub fn target_class(m: &mut impl Mem, obj: Ptr) -> R<u32> {
    if m.get_type(obj)? == 1 { character_class(m, obj) } else { building_class(m, obj) }
}

/// Returns 0x10 for walls, 4 for Town Hall, Clan Castle and Builder Hall, 8 for storages (not the Blacksmith), else
/// 0x20.
fn building_class(m: &mut impl Mem, obj: Ptr) -> R<u32> {
    if is_wall(m, obj)? {
        return Ok(0x10);
    }
    let data = m.ptr(obj, 0x18, "obj+0x18 data")?;
    if m.def_word(data, 0x11e, "BuildingData+0x11e Bunker")? != 0
        || m.def_word(data, DEF_CLASS_72, "BuildingClass+0x72 Town Hall")? != 0
    {
        return Ok(4);
    }
    // A Builder Hall counts when its village type is 0 or above.
    if m.def_word(data, DEF_CLASS_73, "BuildingClass+0x73 BB Builder Hall")? != 0
        && m.def_word(data, 0x74, "BuildingData+0x74 VillageType")? >= 0
    {
        return Ok(4);
    }
    if m.def_word(data, DEF_STORAGE, "no BuildingData+0x2f8 storage word")? == 0
        || m.def_word(data, 0x11f, "BuildingData+0x11f Blacksmith")? != 0
    {
        return Ok(0x20);
    }
    Ok(8)
}

/// Returns 1 for sieges, 0x40 for heroes, 0x80 for totems, 0x100 for one other flagged kind, else 2.
fn character_class(m: &mut impl Mem, obj: Ptr) -> R<u32> {
    let data = m.ptr(obj, 0x18, "obj+0x18 data")?;
    if m.def_word(data, DEF_SIEGE, "CharacterData vt+0xc0 siege")? != 0 {
        return Ok(1);
    }
    if is_hero(m, obj)? {
        return Ok(0x40);
    }
    if m.def_word(data, 0x233, "CharacterData+0x233 IsTotem")? != 0 {
        return Ok(0x80);
    }
    Ok(if m.def_word(data, 0x234, "CharacterData+0x234")? != 0 { 0x100 } else { 2 })
}
