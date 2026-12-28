//! Addresses for objects created during a battle, taken from recorded births or from the run's own pool.
use crate::char_ctor::{Born, HeapWords};
use crate::image::{Image, Obj};
use crate::mem::Ptr;
use crate::modifier_ctor::AbilitySlot;
use crate::memory::Overlay;
use crate::preferences::own_addr;

pub(super) const CHARACTER: u8 = 0;
/// CharacterData bunker component slot and its bit of +0x34
pub(super) const BUNKER_SLOT: u64 = 0x70;

/// One birth asked for: the object's pool and its data GlobalID.
pub struct Ask {
    pub pool: u8,
    pub data: u32,
}

pub trait BirthAlloc: HeapWords {
    /// The newborn's addresses (a character's components too; a spell has none: 0), not one already in `made`.
    fn object(&self, img: &Image, overlay: &Overlay, ask: Ask) -> Option<Born<'_>>;
    /// The abilities of newborn `ch`; `gids`: those its data and kit name.
    fn abilities(&self, img: &Image, ch: Ptr, gids: &[u32]) -> Vec<AbilitySlot>;
    /// A granted ability.
    fn granted(&self, img: &Image, gid: u32) -> Option<AbilitySlot>;
    /// The bunker component of newborn `ch`, if it can have one (freed again when the ctor made none).
    fn bunker(&self, ch: Ptr) -> Option<Ptr>;
    /// Byte length of a newborn object of `pool`.
    fn len(&self, pool: u8) -> usize;
    /// The BunkerSlots record of a newborn bunker, before a BunkerTroops fill.
    fn slots(&self, img: &Image, overlay: &Overlay) -> Option<Obj>;
    /// The buffer a parent's summon list grown to `cap` entries stands in.
    fn summon_list(&self, parent: Ptr, cap: i32) -> Option<u64>;
}

/// The run's own head for data `gid`, else a recorded one.
pub(super) fn head_of(img: &Image, gid: u32) -> Option<Ptr> {
    let own = own_addr(gid);
    if img.defs.contains_key(&own) {
        return Some(own);
    }
    img.defs.head_of(gid)
}
