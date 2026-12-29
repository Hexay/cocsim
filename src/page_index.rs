//! Page → position for the objects of an image. The run's own allocators (setup/pool_alloc.rs, run/pool.rs) fill
//! eight regions densely from their start: those are plain arrays. Any other page goes through the hashed table.
use super::page_table::PageTable;

const NONE: u32 = u32::MAX;
/// `page >> REGION` of the first region; the others follow 0x80 apart, each with one for late joiners right after it.
const REGION: u32 = 20;
const FIRST: u64 = 0x5e00;
/// Pages of a region held in its array at most.
const ROOM: u64 = 1 << 16;

#[derive(Default, Clone)]
pub struct PageIndex {
    near: [Vec<u32>; 8],
    far: PageTable,
}

/// (region, page within it) of a page an array may hold.
#[inline(always)]
fn place(page: u64) -> Option<(usize, usize)> {
    let r = (page >> REGION).wrapping_sub(FIRST);
    let i = page & ((1 << REGION) - 1);
    (r & !0x181 == 0 && i < ROOM).then_some(((r >> 6 | r & 1) as usize, i as usize))
}

impl PageIndex {
    #[inline]
    pub fn get(&self, page: u64) -> Option<u32> {
        match place(page) {
            Some((r, i)) => self.near[r].get(i).copied().filter(|&v| v != NONE),
            None => self.far.get(page),
        }
    }

    pub fn set(&mut self, page: u64, v: Option<u32>) {
        let Some((r, i)) = place(page) else { return self.far.set(page, v) };
        let near = &mut self.near[r];
        if i >= near.len() {
            if v.is_none() {
                return;
            }
            near.resize(i + 1, NONE);
        }
        near[i] = v.unwrap_or(NONE);
    }

    /// Adds `by` to every position from `from` on (an entry joined or left before them).
    pub fn shift(&mut self, from: u32, by: i32) {
        for v in self.near.iter_mut().flatten() {
            *v = if *v >= from && *v != NONE { v.wrapping_add_signed(by) } else { *v };
        }
        self.far.shift(from, by);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn arrays_and_table_answer_as_one_map() {
        let pages = [0x5e00_00000, 0x5e00_00007, 0x5e80_00001, 0x5f00_00fff, 0x5f80_00002, 0x5f00_10000, 0x5e01_00000, 0x5dff_fffff,
                     0x5e40_00000, 0x6000_00000, 0x7100_0000_0000, 3];
        let (mut ix, mut map) = (PageIndex::default(), BTreeMap::new());
        for (n, &p) in pages.iter().enumerate() {
            ix.set(p, Some(n as u32));
            map.insert(p, n as u32);
        }
        ix.set(pages[1], None);
        ix.set(0x5e00_00500, None);
        map.remove(&pages[1]);
        ix.shift(4, 1);
        map.values_mut().filter(|v| **v >= 4).for_each(|v| *v += 1);
        for p in pages.iter().flat_map(|p| [p - 1, *p, p + 1]) {
            assert_eq!(ix.get(p), map.get(&p).copied(), "{p:#x}");
        }
    }
}
