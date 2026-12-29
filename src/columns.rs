//! The rows of the static tables: a value by its offset in the game's structure, found without hashing.
use super::fast_hash::FastMap;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

/// Offsets below this are indexed directly.
const DIRECT: u64 = 0x1000;

#[derive(Clone)]
pub struct Columns<V> {
    /// by offset: position in `vals` + 1, 0 for none
    at: Vec<u16>,
    vals: Vec<V>,
    far: FastMap<u64, V>,
}

impl<V> Default for Columns<V> {
    fn default() -> Self {
        Columns { at: Vec::new(), vals: Vec::new(), far: FastMap::default() }
    }
}

impl<V> Columns<V> {
    #[inline]
    pub fn get(&self, off: &u64) -> Option<&V> {
        match self.at.get(*off as usize) {
            Some(0) => None,
            Some(&i) => self.vals.get(i as usize - 1),
            None if *off < DIRECT => None,
            None => self.far.get(off),
        }
    }

    pub fn insert(&mut self, off: u64, v: V) {
        if off >= DIRECT {
            self.far.insert(off, v);
            return;
        }
        if self.at.len() <= off as usize {
            self.at.resize(off as usize + 1, 0);
        }
        match self.at[off as usize] {
            0 => {
                self.vals.push(v);
                self.at[off as usize] = self.vals.len() as u16;
            }
            i => self.vals[i as usize - 1] = v,
        }
    }
}

impl<V> FromIterator<(u64, V)> for Columns<V> {
    fn from_iter<I: IntoIterator<Item = (u64, V)>>(it: I) -> Self {
        let mut c = Columns::default();
        it.into_iter().for_each(|(off, v)| c.insert(off, v));
        c
    }
}

/// A table every battle reads and none changes: copies share it.
#[derive(Clone, Default)]
pub struct Shared<T>(Arc<T>);

impl<T> Deref for Shared<T> {
    type Target = T;
    #[inline(always)]
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_answers_as_a_map() {
        let cols = [(0u64, 5), (0x24e, 1), (0xfff, 2), (0x1000, 3), (0x10500, 4), (0x24e, 6)];
        let (row, map): (Columns<i64>, FastMap<u64, i64>) = (cols.into_iter().collect(), cols.into_iter().collect());
        for off in (0..0x1100).chain([0x10500, 0x10501, u64::MAX]) {
            assert_eq!(row.get(&off), map.get(&off), "{off:#x}");
        }
        let short: Columns<i64> = [(8, 1)].into_iter().collect();
        assert_eq!((short.get(&8), short.get(&9), short.get(&0x2000)), (Some(&1), None, None));
    }
}
