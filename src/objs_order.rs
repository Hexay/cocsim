//! The index of `Objs` (objs.rs), shared by its copies until an object joins or leaves one of them.
use super::page_index::PageIndex;
use std::sync::Arc;

#[derive(Default, Clone)]
pub struct Order {
    pub keys: Vec<u64>,
    /// the pool of each
    pub of: Vec<u8>,
    /// page → position of the last object that starts at or before its end
    pub pages: PageIndex,
    /// the addresses of each pool's objects, in order
    pub pools: Vec<(u8, Arc<Vec<u64>>)>,
}

impl Order {
    fn pool(&mut self, p: u8) -> &mut Vec<u64> {
        let i = self.pools.iter().position(|e| e.0 == p).unwrap_or_else(|| {
            self.pools.push((p, Arc::default()));
            self.pools.len() - 1
        });
        Arc::make_mut(&mut self.pools[i].1)
    }

    pub fn join(&mut self, p: u8, k: u64) {
        let v = self.pool(p);
        let i = v.partition_point(|&x| x < k);
        v.insert(i, k);
    }

    pub fn leave(&mut self, p: u8, k: u64) {
        self.pool(p).retain(|&x| x != k);
    }
}
