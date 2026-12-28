//! The listener lists on hitpoints that radius marks fill. They are laid between passes, so a hit in the marking pass
//! finds none.
use super::env_shot::add_run_list;
use crate::image::Image;
use crate::mem::{ADDR_MASK, Ptr};
use crate::shot_object::RUN_LIST_STRIDE;

pub const LISTENERS: Ptr = 0x79_0000_0000_0000;

fn word(img: &Image, a: Ptr, n: u64) -> Option<u64> {
    (0..n).rev().try_fold(0u64, |v, i| Some(v << 8 | img.byte(a + i)? as u64))
}

/// Adds `combat` to `hp`'s listener list, creating the list the first time.
pub fn lay_mark(img: &mut Image, hp: Ptr, combat: Ptr) {
    let Some(gid) = word(img, hp + 8, 8).and_then(|o| word(img, (o & ADDR_MASK) + 0x30, 4)) else { return };
    let idx = (gid as u32).wrapping_sub(500_000_000);
    let list = LISTENERS + RUN_LIST_STRIDE * idx as u64;
    let n = if img.objs.contains_key(&list) { word(img, list + 0xc, 4).unwrap_or(0) } else { 0 };
    let mut members: Vec<Ptr> = (0..n).filter_map(|i| word(img, list + 0x10 + 8 * i, 8)).collect();
    members.push(combat);
    add_run_list(img, LISTENERS, idx, &members);
    for (i, b) in list.to_le_bytes().iter().enumerate() {
        img.poke(hp + 0x130 + i as u64, *b);
    }
}
