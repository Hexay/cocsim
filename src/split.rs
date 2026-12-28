//! A splitting troop such as the Meteor Golem: its single attack, its death and the landing of its thrown projectile
//! produce smaller troops that can inherit its share of HP and its lifetime.
use super::char_ctor::cdata;
use super::mem::{Mem, Ptr, R};

/// A CharacterData pseudo column added by the data export.
pub const SPLITS_BACK: u64 = 0x80c;

/// The SecondaryTroop's MergeToCharacter is `data` itself.
pub fn merges_back(c: &mut impl Mem, data: Ptr) -> R<bool> {
    Ok(cdata(c, data, SPLITS_BACK, "SecondaryTroop MergeToCharacter is this data")? != 0)
}

/// What a child takes from its parent: HP share over `div` (10000, or 20000 for the two parents of a merge), lifetime
/// and countdown, and `shield` as ms of full damage immunity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inherit {
    pub shield: i32,
    pub pct: i32,
    pub div: i32,
    pub lifetime: bool,
    pub life: i32,
}

/// With the child data's InheritHealthPercentage (+0x434), the parent's words.
pub fn inherit_of(c: &mut impl Mem, kid_data: Ptr, parent: Ptr) -> R<Option<Inherit>> {
    if cdata(c, kid_data, 0x434, "CharacterData+0x434 InheritHealthPercentage")? == 0 {
        return Ok(None);
    }
    Ok(Some(Inherit {
        pct: c.i32(parent, 0x224, "char+0x224 HP %")?,
        div: 10000,
        shield: 0,
        lifetime: c.u8(parent, 0x18f, "char+0x18f lifetime")? != 0,
        life: c.i32(parent, 0x1d0, "char+0x1d0 lifetime")?,
    }))
}

/// Max HP (×100) · pct / div, at least 1.
pub fn inherited_hp(max: i32, pct: i32, div: i32) -> i32 {
    max.wrapping_mul(pct).wrapping_div(div).max(1)
}

/// Copies the parent's lifetime to the child. A child with no lifetime and `AvoidNoise` is also marked on its movement.
pub fn inherit_apply(c: &mut impl Mem, ch: Ptr, hp: Ptr, mov: Ptr, i: &Inherit) -> R<()> {
    let max = c.i32(hp, 0x1c, "hp+0x1c max hp")?;
    let v = inherited_hp(max, i.pct, i.div);
    c.set_i32(hp, 0x20, v.wrapping_mul(100).min(max), "no hp+0x20 hp word")?;
    c.write(ch + 0x18f, 1, i.lifetime as u64, "char+0x18f lifetime")?;
    c.set_i32(ch, 0x1d0, i.life, "char+0x1d0 lifetime")?;
    if mov == 0 {
        return Ok(());
    }
    let data = c.ptr(ch, 0x18, "char+0x18 data")?;
    let avoid = !i.lifetime && cdata(c, data, 0x3e0, "CharacterData+0x3e0 AvoidNoise")? != 0;
    c.write(mov + 0x1a2, 1, avoid as u64, "mov+0x1a2")
}
