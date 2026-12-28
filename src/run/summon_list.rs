//! A parent's list of its summoned units. Dead or removed summons are taken out of it.
use super::env::BattleEnv;
use super::env_shot::RUN_HEAP;
use super::alloc::BirthAlloc;
use crate::char_ctor::w64;
use crate::image::{Image, Obj};
use crate::mem::{ADDR_MASK, Mem, Ptr, R};
use crate::object_removed::shifted;

pub const LIST: u64 = 0x158;
const CAP: u64 = 0x160;

fn word(img: &Image, a: Ptr, n: usize) -> Option<u64> {
    let (b, _, by) = img.holding(a)?;
    let o = ((a & ADDR_MASK) - b) as usize;
    (o + n <= by.len()).then(|| by[o..o + n].iter().rev().fold(0u64, |v, x| v << 8 | *x as u64))
}

fn poke(img: &mut Image, a: Ptr, v: u64, n: usize) {
    for i in 0..n {
        img.poke(a + i as u64, (v >> (8 * i)) as u8);
    }
}

/// The buffer `parent` +0x158 names, masked (0: none).
pub fn buffer(img: &Image, parent: Ptr) -> Ptr {
    word(img, parent + LIST, 8).unwrap_or(0) & ADDR_MASK
}

/// Gives the parent's list its new buffer after it has grown.
pub(super) fn lay_buffer(c: &mut BattleEnv, al: &dyn BirthAlloc, parent: Ptr) -> R<()> {
    let cap = c.i32(parent, CAP, "char+0x160 summon list capacity")?;
    al.summon_list(parent, cap).map_or(Ok(()), |w| w64(c, parent + LIST, w))
}

/// Child `child` built: its entry `slot` in `parent`'s buffer. `old`: the buffer before the add (a grow laid a new
/// one, which takes the entries below `slot`).
pub fn list_child(img: &mut Image, parent: Ptr, old: Ptr, slot: i32, child: Ptr) {
    let buf = buffer(img, parent);
    let cap = word(img, parent + CAP, 4).unwrap_or(0) as i32;
    if buf == 0 || !(0..cap).contains(&slot) {
        return;
    }
    if !img.objs.contains_key(&buf) {
        let mut bytes = vec![0u8; 8 * cap as usize];
        if let Some(o) = img.objs.get(&old).filter(|o| old != buf && o.pool == RUN_HEAP) {
            let n = (8 * slot as usize).min(o.bytes.len());
            bytes[..n].copy_from_slice(&o.bytes[..n]);
            img.objs.remove(&old);
        }
        img.objs.insert(buf, Obj { pool: RUN_HEAP, bytes });
    }
    poke(img, buf + 8 * slot as u64, child, 8);
}

/// `gone`'s entry out of `parent`'s first `live` entries; false when the run holds no buffer or `gone` is not on it.
pub fn drop_listed(img: &mut Image, parent: Ptr, gone: Ptr, live: i32) -> bool {
    let buf = buffer(img, parent);
    let Some(entries) = (0..live.max(0) as u64).map(|i| word(img, buf + 8 * i, 8).map(|w| w & ADDR_MASK))
        .collect::<Option<Vec<Ptr>>>() else { return false };
    let Some((i, rest)) = shifted(&entries, gone) else { return false };
    for (j, e) in rest.into_iter().enumerate() {
        poke(img, buf + 8 * (i + j) as u64, e, 8);
    }
    true
}
