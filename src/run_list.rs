//! Grows a target list of a piercing shot, moving it elsewhere once it no longer fits behind its header.
use super::mem::{Mem, Ptr, R, missing};
use super::shot_object::{RUN_LISTS, RUN_LIST_ROOM, RUN_LIST_STRIDE, run_list_of};

const GROWN: Ptr = 0x7a_0000_0000_0000;
const GROWN_END: Ptr = 0x7b_0000_0000_0000;
/// more than the objects of a battle a list can hold
const GROWN_ROOM: i32 = 2048;
const GROWN_BYTES: usize = 8 * GROWN_ROOM as usize;

/// The grown data block an address lies in.
pub fn grown_of(a: Ptr) -> Option<Ptr> {
    (GROWN..GROWN_END).contains(&a).then(|| a - (a - GROWN) % GROWN_BYTES as u64)
}

/// The blocks (address, bytes) of the run list an address lies in; image.rs `poke` allocates them with the first store.
pub fn blocks_of(a: Ptr) -> impl Iterator<Item = (Ptr, usize)> {
    let list = run_list_of(a).map(|l| [(l, 0x10), (l + 0x10, 8 * RUN_LIST_ROOM as usize)]);
    list.into_iter().flatten().chain(grown_of(a).map(|l| (l, GROWN_BYTES)))
}

/// Grows `list`, which is full at `n` entries.
pub fn grow(c: &mut impl Mem, list: Ptr, n: i32, what: &str) -> R<()> {
    let cap = if n != 0 { n.wrapping_mul(2) } else { 5 };
    if list < RUN_LISTS || cap > GROWN_ROOM {
        return missing(format!("unsupported {what} grow"));
    }
    let to = GROWN + (list - RUN_LISTS) / RUN_LIST_STRIDE * GROWN_BYTES as u64;
    let data = c.ptr(list, 0, what)?;
    if cap > RUN_LIST_ROOM && data != to {
        for i in 0..n as u64 {
            let v = c.ptr(data, 8 * i, what)?;
            c.write(to + 8 * i, 8, v, what)?;
        }
        c.write(list, 8, to, what)?;
    }
    c.set_i32(list, 8, cap, what)
}
