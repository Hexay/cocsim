//! Tests an object's combat item type (troop, spell, hero, siege or pet), used to pick a projectile variant by target.
use super::mem::{Mem, Ptr, R, missing};
use super::step::DEF_SIEGE;
use super::vt::data_type;

const HERO: i32 = 0x1b;
const PET: i32 = 0x48;

pub fn is_combat_item_type(m: &mut impl Mem, obj: Ptr, ty: i32) -> R<bool> {
    if obj == 0 {
        return Ok(false);
    }
    let data = m.ptr(obj, 0x18, "obj+0x18 data")?;
    if data == 0 {
        return Ok(false);
    }
    Ok(combat_item_type(m, obj, data)? == ty)
}

/// Returns 2 for heroes, 4 for pets, 3 for sieges and 0 otherwise.
fn combat_item_type(m: &mut impl Mem, obj: Ptr, data: Ptr) -> R<i32> {
    if m.get_type(obj)? != 1 {
        return missing("unsupported building data vt+0xc0");
    }
    Ok(match data_type(m, data)? {
        HERO => 2,
        PET => 4,
        _ if m.def_word(data, DEF_SIEGE, "CharacterData siege (vt+0xc0 == 3)")? != 0 => 3,
        _ => 0,
    })
}
