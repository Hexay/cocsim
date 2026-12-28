//! Grows a target list of a piercing shot, moving it elsewhere once it no longer fits behind its header.
use super::mem::{Mem, Ptr, R, missing};
use super::shot_object::{RUN_LISTS, RUN_LIST_ROOM, RUN_LIST_STRIDE, run_list_of};

const GROWN: Ptr = 0x7a_0000_0000_0000;
const GROWN_END: Ptr = 0x7b_0000_0000_0000;
/// more than the objects of a battle a list can hold
const GROWN_ROOM: i32 = 2048;
const GROWN_BYTES: usize = 8 * GROWN_ROOM as usize;

/// The per-group arrays of a piercing shot, two blocks (ids, hits) per projectile.
const GROUPS: Ptr = 0x7b_0000_0000_0000;
const GROUPS_END: Ptr = 0x7c_0000_0000_0000;
const GROUPS_ROOM: i32 = 512;
const GROUPS_BYTES: usize = 4 * GROUPS_ROOM as usize;
const HITS: u64 = 0x140;

fn groups_of(a: Ptr) -> Option<Ptr> {
    (GROUPS..GROUPS_END).contains(&a).then(|| a - (a - GROUPS) % GROUPS_BYTES as u64)
}

/// Makes room in projectile `p`'s array of words at +`off`, which is full at `n` entries.
pub fn grow_words(c: &mut impl Mem, p: Ptr, off: u64, n: i32, what: &str) -> R<()> {
    let cap = if n != 0 { n.wrapping_mul(2) } else { 5 };
    if cap > GROUPS_ROOM {
        return missing(format!("unsupported {what} grow"));
    }
    if n == 0 {
        let gid = c.i32(p, 0x30, "obj+0x30 gid")? as u32 as u64;
        let block = 2 * gid + (off == HITS) as u64;
        c.write(p + off, 8, GROUPS + block * GROUPS_BYTES as u64, what)?;
    }
    c.set_i32(p, off + 8, cap, what)
}

/// The grown data block an address lies in.
pub fn grown_of(a: Ptr) -> Option<Ptr> {
    (GROWN..GROWN_END).contains(&a).then(|| a - (a - GROWN) % GROWN_BYTES as u64)
}

/// The blocks (address, bytes) of the run list an address lies in; image.rs `poke` allocates them with the first store.
pub fn blocks_of(a: Ptr) -> impl Iterator<Item = (Ptr, usize)> {
    let list = run_list_of(a).map(|l| [(l, 0x10), (l + 0x10, 8 * RUN_LIST_ROOM as usize)]);
    list.into_iter().flatten().chain(grown_of(a).map(|l| (l, GROWN_BYTES)))
        .chain(groups_of(a).map(|l| (l, GROUPS_BYTES)))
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
