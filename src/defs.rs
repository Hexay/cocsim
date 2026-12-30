//! The static data an image holds (F records, or the run's own heads: setup/statics.rs): address → bytes. Copies of
//! an image share it; the first store into a shared one copies it. Heads are found by address and by GlobalID through
//! an index made on first use after a store.
use super::image::Obj;
use super::fast_hash::FastMap;
use super::objs::Objs;
use std::collections::{BTreeMap, HashMap};
use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

#[derive(Default)]
struct Index {
    gids: FastMap<u64, u32>,
    /// the lowest head of each GlobalID
    first: FastMap<u32, u64>,
    /// the highest
    last: Arc<HashMap<u32, u64>>,
    held: Objs,
}

/// of a head in `Index::held`
const HEAD: u8 = 255;

#[derive(Default)]
struct Inner {
    heads: BTreeMap<u64, Vec<u8>>,
    index: OnceLock<Index>,
}

impl Clone for Inner {
    fn clone(&self) -> Self {
        Inner { heads: self.heads.clone(), index: OnceLock::new() }
    }
}

#[derive(Default, Clone)]
pub struct Defs(Rc<Inner>);

impl Defs {
    fn index(&self) -> &Index {
        self.0.index.get_or_init(|| {
            let mut ix = Index { held: Objs::of(self.0.heads.iter().map(|(a, h)| (*a, Obj::new(HEAD, h.clone())))), ..Default::default() };
            let mut last = HashMap::new();
            for (a, g) in self.0.heads.iter().filter_map(|(a, h)| Some((*a, head_gid(h)?))) {
                ix.gids.insert(a, g);
                ix.first.entry(g).or_insert(a);
                last.insert(g, a);
            }
            ix.last = Arc::new(last);
            ix
        })
    }

    /// Whether both are one unwritten copy.
    pub fn same(&self, other: &Defs) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// (start, bytes) of the head holding `a`.
    #[inline]
    pub fn holding(&self, a: u64) -> Option<(u64, &[u8])> {
        self.index().held.holding(a).map(|(b, o)| (b, &o.bytes[..]))
    }

    /// The last head starting at or before `a`, with its GlobalID; None when that one is too short to have one.
    #[inline]
    pub fn before(&self, a: u64) -> Option<(u64, u32)> {
        let k = self.index().held.before(a)?;
        Some((k, self.gid_at(k)?))
    }

    /// The GlobalID of the head at `a`.
    #[inline]
    pub fn gid_at(&self, a: u64) -> Option<u32> {
        self.index().gids.get(&a).copied()
    }

    /// The last head of each GlobalID, in address order.
    pub fn last_heads(&self) -> Arc<HashMap<u32, u64>> {
        self.index().last.clone()
    }

    /// The first head of data `gid`, in address order.
    pub fn head_of(&self, gid: u32) -> Option<u64> {
        self.index().first.get(&gid).copied()
    }
}

impl Deref for Defs {
    type Target = BTreeMap<u64, Vec<u8>>;
    fn deref(&self) -> &Self::Target {
        &self.0.heads
    }
}

impl DerefMut for Defs {
    fn deref_mut(&mut self) -> &mut Self::Target {
        let inner = Rc::make_mut(&mut self.0);
        inner.index.take();
        &mut inner.heads
    }
}

impl FromIterator<(u64, Vec<u8>)> for Defs {
    fn from_iter<I: IntoIterator<Item = (u64, Vec<u8>)>>(it: I) -> Self {
        Defs(Rc::new(Inner { heads: it.into_iter().collect(), index: OnceLock::new() }))
    }
}

/// The GlobalID at a head's +0x18.
pub fn head_gid(h: &[u8]) -> Option<u32> {
    h.get(0x18..0x1c).map(|b| u32::from_le_bytes(b.try_into().unwrap()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(gid: u32) -> Vec<u8> {
        let mut h = vec![0; 0x40];
        h[0x18..0x1c].copy_from_slice(&gid.to_le_bytes());
        h
    }

    #[test]
    fn the_index_follows_stores() {
        let mut d: Defs = [(0x2000, head(7)), (0x1000, head(7))].into_iter().collect();
        let copy = d.clone();
        assert_eq!((d.gid_at(0x2000), d.head_of(7), d.head_of(8)), (Some(7), Some(0x1000), None));
        d.insert(0x3000, head(8));
        assert_eq!((d.head_of(8), copy.head_of(8)), (Some(0x3000), None));
    }
}
