//! A small open-addressing table from a number (a memory page, a line) to a position, for tables that are probed far
//! more often than they change. At most half full; neighbouring
//! keys start in one cache line. `Pages`: the pages a write map (writes.rs) touches.
use super::mem::ADDR_MASK;

const FREE: u64 = u64::MAX;
const NONE: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Slot {
    key: u64,
    val: u32,
}

const EMPTY: Slot = Slot { key: FREE, val: NONE };

#[derive(Default, Clone)]
pub struct PageTable {
    slots: Vec<Slot>,
    /// slots taken, those set back to None included
    used: usize,
}

impl PageTable {
    /// Where the probe for `k` starts.
    #[inline]
    fn home(&self, k: u64) -> usize {
        ((k >> 2).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32 << 2 | k & 3) as usize & (self.slots.len() - 1)
    }

    /// Takes `k` out; the entries whose probe passed its slot move up.
    pub fn remove(&mut self, k: u64) {
        let mut hole = self.slot(k);
        if self.slots[hole].key != k {
            return;
        }
        let mask = self.slots.len() - 1;
        let mut j = hole;
        loop {
            j = (j + 1) & mask;
            if self.slots[j].key == FREE {
                break;
            }
            let home = self.home(self.slots[j].key);
            if (j.wrapping_sub(home) & mask) >= (j.wrapping_sub(hole) & mask) {
                self.slots[hole] = self.slots[j];
                hole = j;
            }
        }
        self.slots[hole] = EMPTY;
        self.used -= 1;
    }

    /// The slot of `k`, or the free one that ends its probe. The table has free slots.
    #[inline]
    fn slot(&self, k: u64) -> usize {
        let mask = self.slots.len() - 1;
        let mut i = self.home(k);
        while self.slots[i].key != k && self.slots[i].key != FREE {
            i = (i + 1) & mask;
        }
        i
    }

    #[inline]
    pub fn get(&self, k: u64) -> Option<u32> {
        if self.slots.is_empty() {
            return None;
        }
        // a free slot holds NONE
        let v = self.slots[self.slot(k)].val;
        (v != NONE).then_some(v)
    }

    pub fn set(&mut self, k: u64, v: Option<u32>) {
        if 2 * (self.used + 1) > self.slots.len() {
            self.grow();
        }
        let i = self.slot(k);
        if self.slots[i].key == FREE {
            if v.is_none() {
                return;
            }
            self.slots[i].key = k;
            self.used += 1;
        }
        self.slots[i].val = v.unwrap_or(NONE);
    }

    fn grow(&mut self) {
        let live: Vec<Slot> = self.slots.iter().copied().filter(|s| s.val != NONE).collect();
        let n = (4 * (live.len() + 1)).next_power_of_two().max(16);
        self.slots = vec![EMPTY; n];
        self.used = live.len();
        for s in live {
            let i = self.slot(s.key);
            self.slots[i] = s;
        }
    }

    /// Adds `by` to every position from `from` on (an entry joined or left before them).
    pub fn shift(&mut self, from: u32, by: i32) {
        for Slot { val: v, .. } in &mut self.slots {
            *v = if *v >= from && *v != NONE { v.wrapping_add_signed(by) } else { *v };
        }
    }
}

const PAGES: usize = 512;

/// The lines of 64 bytes that may hold a store, a word of 64 bits per page of 4 KB (folded): at its plain or a high
/// address (one with a bit above ADDR_MASK, e.g. env_hit.rs SHADOW), and at a high one.
#[derive(Clone)]
pub struct Pages {
    pub any: [u64; PAGES],
    pub high: [u64; PAGES],
}

impl Pages {
    pub fn none() -> Box<Pages> {
        Box::new(Pages { any: [0; PAGES], high: [0; PAGES] })
    }

    pub fn add(&mut self, a: u64) {
        let (w, bit) = page(a & ADDR_MASK);
        self.any[w] |= bit;
        if a & !ADDR_MASK != 0 {
            self.high[w] |= bit;
        }
    }
}

/// (word, bit) of an address's line in `Pages`.
#[inline(always)]
pub fn page(a: u64) -> (usize, u64) {
    ((a >> 12 ^ a >> 33) as usize % PAGES, 1 << (a >> 6 & 63))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_positions_through_growth_and_shifts() {
        let mut t = PageTable::default();
        assert_eq!(t.get(3), None);
        (0..500).for_each(|k| t.set(k * 7, Some(k as u32)));
        t.shift(100, 1);
        t.set(7, None);
        assert_eq!((t.get(99 * 7), t.get(100 * 7), t.get(7), t.get(8)), (Some(99), Some(101), None, None));
    }

    #[test]
    fn removal_keeps_the_others_reachable() {
        let mut t = PageTable::default();
        (0..300).for_each(|k| t.set(k * k, Some(k as u32)));
        (0..300).filter(|k| k % 3 != 0).for_each(|k| t.remove(k * k));
        assert!((0..300u64).all(|k| t.get(k * k) == (k % 3 == 0).then_some(k as u32)));
    }
}
