//! The tile map emulated from the image's buildings (walk_map.rs `INFERENCE`), kept with the image: it is
//! built again only when a building fell or rose, or a wall's cost or jump state changed, as seen by the reader.
use super::astar::Tile;
use super::image::Image;
use super::footprints::{Footprint, Footprints};
use super::goal_map::Rooms;
use super::mem::{Mem, Ptr, R};
use super::object::hp_0_test;
use super::walk_map::live_cost;
use std::sync::{Arc, OnceLock};

/// What a building puts on the map now; None: it has fallen.
type Stand = Option<(i32, bool)>;

pub struct TileMap {
    pub w: i32,
    pub h: i32,
    pub tiles: Vec<Tile>,
    /// Fallen buildings stay in their tile lists until the object is freed.
    pub objs: Vec<Vec<Ptr>>,
    rooms: OnceLock<Arc<Rooms>>,
    of: Arc<Footprints>,
    stands: Vec<Stand>,
}

const SIDE: i32 = crate::geom::MAP_TILES;

/// (wall cost, jumped) of a live building, 0 for another than a wall.
fn stand(m: &mut impl Mem, img: &Image, f: &Footprint) -> R<Stand> {
    if !hp_0_test(m, f.at)? {
        return Ok(None);
    }
    if !f.wall {
        return Ok(Some((0, false)));
    }
    let laid = img.repriced.borrow().get(&f.at).copied();
    let cost = laid.map_or_else(|| live_cost(m, f.at, img.wall_costs.get(&f.at).copied().flatten()), Ok)?;
    Ok(Some((cost, m.i32(f.at, 0x120, "wall+0x120 jumped")? > 0)))
}

/// The map over the buildings of `img`, read through `m` (the run's view: a kill earlier in the pass already
/// frees its footprint).
pub fn tile_map(m: &mut impl Mem, img: &Image) -> R<Arc<TileMap>> {
    let of = img.footprints(m)?;
    let stands = of.all.iter().map(|f| stand(m, img, f)).collect::<R<Vec<Stand>>>()?;
    if let Some(map) = img.views.tile_map.borrow().as_ref().filter(|t| Arc::ptr_eq(&t.of, &of) && t.stands == stands) {
        return Ok(map.clone());
    }
    let map = Arc::new(TileMap::new(of, stands));
    *img.views.tile_map.borrow_mut() = Some(map.clone());
    Ok(map)
}

/// The tiles from `lo` to `lo + n` tiles that a footprint touches.
fn touched(lo: i32, n: i32) -> std::ops::Range<i32> {
    (lo >> 9).max(0)..((lo + n * 512 + 511) >> 9).min(SIDE)
}

impl TileMap {
    fn new(of: Arc<Footprints>, stands: Vec<Stand>) -> Self {
        let (w, n) = (SIDE, (SIDE * SIDE) as usize);
        let (mut tiles, mut objs) = (vec![Tile::default(); n], vec![Vec::new(); n]);
        for (f, stand) in of.all.iter().zip(&stands) {
            for ty in touched(f.y, f.h) {
                for tx in touched(f.x, f.w) {
                    let i = (tx + ty * w) as usize;
                    objs[i].push(f.at);
                    if let Some((cost, jumped)) = stand.filter(|_| f.wall) {
                        tiles[i].cost = tiles[i].cost.max(cost);
                        tiles[i].flags |= 4 | jumped as u8;
                    }
                }
            }
            for (sx, sy) in f.subtiles().filter(|_| stand.is_some()) {
                tiles[(sx / 2 + sy / 2 * w) as usize].mask |= 1 << (sx % 2 + 2 * (sy % 2));
            }
        }
        TileMap { w, h: SIDE, tiles, objs, rooms: OnceLock::new(), of, stands }
    }

    /// A building that stood on `old` has fallen or gone.
    pub fn lost_since(&self, old: &TileMap) -> bool {
        if Arc::ptr_eq(&self.of, &old.of) {
            return old.stands.iter().zip(&self.stands).any(|(a, b)| a.is_some() && b.is_none());
        }
        old.standing().any(|b| self.standing().all(|n| n != b))
    }

    fn standing(&self) -> impl Iterator<Item = Ptr> + '_ {
        self.of.all.iter().zip(&self.stands).filter(|(_, s)| s.is_some()).map(|(f, _)| f.at)
    }

    pub fn rooms(&self) -> Arc<Rooms> {
        self.rooms.get_or_init(|| Arc::new(Rooms::of(self.w, self.h, &self.tiles))).clone()
    }
}
