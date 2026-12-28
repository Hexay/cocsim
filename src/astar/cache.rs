//! The pathfinder's cache of 30 tile paths, keyed by start, goal and wall mode. A wall price reverting clears nothing,
//! so a hit can reuse a path found at the older price.
use crate::tile_map::TileMap;
use std::sync::Arc;

const SLOTS: usize = 30;
/// Entry +0x10: a longer path is not stored and leaves the slot's old entry.
const CAP: usize = 200;

/// Start tile, goal tile, wall mode +0x14.
pub type Key = (i32, i32, i32);

#[derive(Clone, Default)]
pub struct PathCache {
    slots: Vec<Option<(Key, Arc<[i32]>)>>,
    /// +0x148, kept by a clear
    at: usize,
    /// The map of the last lookup. A building destroyed since then has cleared the cache.
    map: Option<Arc<TileMap>>,
}

impl PathCache {
    pub fn clear(&mut self) {
        self.slots.clear();
    }

    /// The deaths up to `map`.
    pub fn follow(&mut self, map: &Arc<TileMap>) {
        if self.map.as_ref().is_some_and(|old| !Arc::ptr_eq(old, map) && map.lost_since(old)) {
            self.clear();
        }
        self.map = Some(map.clone());
    }

    pub fn get(&self, key: Key) -> Option<Arc<[i32]>> {
        self.slots.iter().flatten().find(|(k, _)| *k == key).map(|(_, tiles)| tiles.clone())
    }

    pub fn put(&mut self, key: Key, tiles: &[i32]) {
        self.at = if self.at > SLOTS - 2 { 0 } else { self.at + 1 };
        if tiles.len() <= CAP {
            self.slots.resize(SLOTS, None);
            self.slots[self.at] = Some((key, tiles.into()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_stays_for_thirty_more_or_a_clear() {
        let mut c = PathCache::default();
        c.put((1, 2, 0x100), &[2, 5]);
        assert_eq!(c.get((1, 2, 0x100)).as_deref(), Some(&[2, 5][..]));
        assert!(c.get((1, 2, 0x11)).is_none() && c.get((2, 1, 0x100)).is_none());
        for i in 0..28 {
            c.put((100 + i, 0, 0x100), &[]);
        }
        assert!(c.get((1, 2, 0x100)).is_some() && c.get((100, 0, 0x100)).is_some_and(|t| t.is_empty()));
        c.put((6, 6, 0x100), &[]);
        c.put((7, 7, 0x100), &[0; 201]);
        assert!(c.get((7, 7, 0x100)).is_none() && c.get((1, 2, 0x100)).is_some(), "too long: the old entry stays");
        for i in 0..30 {
            c.put((200 + i, 0, 0x100), &[]);
        }
        assert!(c.get((1, 2, 0x100)).is_none());
        c.clear();
        assert!(c.get((229, 0, 0x100)).is_none());
    }
}
