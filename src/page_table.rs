//! A small open-addressing table from a number (a memory page, a line) to a position, for tables that are probed far
//! more often than they change. At most a quarter full, so that a miss mostly ends at its first probe. `Pages`: the
//! pages a write map (writes.rs) touches.
use super::mem::ADDR_MASK;

const FREE: u64 = u64::MAX;
const NONE: u32 = u32::MAX;

#[derive(Default, Clone)]
pub struct PageTable {
    keys: Vec<u64>,
    vals: Vec<u32>,
    /// slots taken, those set back to None included
    used: usize,
}

impl PageTable {
    /// Where the probe for `k` starts.
    #[inline]
    fn home(&self, k: u64) -> usize {
        (k.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32) as usize & (self.keys.len() - 1)
    }

    /// Takes `k` out; the entries whose probe passed its slot move up.
    pub fn remove(&mut self, k: u64) {
        let mut hole = self.slot(k);
        if self.keys[hole] != k {
            return;
        }
        let mask = self.keys.len() - 1;
        let mut j = hole;
        loop {
            j = (j + 1) & mask;
            if self.keys[j] == FREE {
                break;
            }
            let home = self.home(self.keys[j]);
            if (j.wrapping_sub(home) & mask) >= (j.wrapping_sub(hole) & mask) {
                (self.keys[hole], self.vals[hole]) = (self.keys[j], self.vals[j]);
                hole = j;
            }
        }
        self.keys[hole] = FREE;
        self.used -= 1;
    }

    /// The slot of `k`, or the free one that ends its probe. The table has free slots.
    #[inline]
    fn slot(&self, k: u64) -> usize {
        let mask = self.keys.len() - 1;
        let mut i = self.home(k);
        while self.keys[i] != k && self.keys[i] != FREE {
            i = (i + 1) & mask;
        }
        i
    }

    #[inline]
    pub fn get(&self, k: u64) -> Option<u32> {
        if self.keys.is_empty() {
            return None;
        }
        let i = self.slot(k);
        (self.keys[i] == k && self.vals[i] != NONE).then(|| self.vals[i])
    }

    pub fn set(&mut self, k: u64, v: Option<u32>) {
        if 4 * (self.used + 1) > self.keys.len() {
            self.grow();
        }
        let i = self.slot(k);
        if self.keys[i] == FREE {
            if v.is_none() {
                return;
            }
            self.keys[i] = k;
            self.used += 1;
        }
        self.vals[i] = v.unwrap_or(NONE);
    }

    fn grow(&mut self) {
        let live: Vec<(u64, u32)> = self.keys.iter().copied().zip(self.vals.iter().copied())
            .filter(|&(k, v)| k != FREE && v != NONE).collect();
        let n = (8 * (live.len() + 1)).next_power_of_two().max(16);
        self.keys = vec![FREE; n];
        self.vals = vec![NONE; n];
        self.used = live.len();
        for (k, v) in live {
            let i = self.slot(k);
            (self.keys[i], self.vals[i]) = (k, v);
        }
    }

    /// Adds `by` to every position from `from` on (an entry joined or left before them).
    pub fn shift(&mut self, from: u32, by: i32) {
        for v in &mut self.vals {
            *v = if *v >= from && *v != NONE { v.wrapping_add_signed(by) } else { *v };
        }
    }
}

const PAGES: usize = 64;

/// A bit per page of 4 KB (folded) that may hold a store: at its plain or a high address (one with a bit above
/// ADDR_MASK, e.g. env_hit.rs SHADOW), and at a high one.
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

/// (word, bit) of an address's page in `Pages`.
#[inline]
pub fn page(a: u64) -> (usize, u64) {
    let p = a >> 12 ^ a >> 33;
    ((p >> 6) as usize % PAGES, 1 << (p % 64))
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
