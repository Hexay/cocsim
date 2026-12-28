//! The buildings' footprints by subtile, kept with the image: the client's tile map holds them too. They stand for as
//! long as no building joins or leaves and none is placed (`Image::poke` drops them then); whether a building is
//! alive is read at each test.
use super::mem::{Mem, Ptr, R};
use super::target_tests::is_wall;
use super::vt::{height, inset, width};
use std::sync::Arc;

/// Subtiles per side of the map.
pub const SIDE: i32 = 2 * crate::geom::MAP_TILES;
const SUB: i32 = 256;

/// One building: its corner (client units), size in tiles, the inset per side (client units; walls 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    pub at: Ptr,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub inset: i32,
    pub wall: bool,
}

pub struct Footprints {
    /// the buildings these were made of (`Objs::pool`)
    pub of: Arc<Vec<Ptr>>,
    pub all: Vec<Footprint>,
    /// end of each subtile's run in `covers`
    ends: Vec<u32>,
    covers: Vec<Ptr>,
}

/// The whole subtiles from `lo + k` to `lo + n·512 − k`, on the map.
fn inside(lo: i32, n: i32, k: i32) -> std::ops::Range<i32> {
    let first = (lo + k + SUB - 1).div_euclid(SUB);
    let last = (lo + n * 512 - k).div_euclid(SUB);
    first.clamp(0, SIDE)..last.clamp(0, SIDE)
}

impl Footprint {
    /// The whole subtiles of the inset footprint.
    pub fn subtiles(self) -> impl Iterator<Item = (i32, i32)> {
        let xs = inside(self.x, self.w, self.inset);
        inside(self.y, self.h, self.inset).flat_map(move |sy| xs.clone().map(move |sx| (sx, sy)))
    }
}

impl Footprints {
    /// Err: a building's data lacks a word.
    pub fn read(m: &mut impl Mem, of: Arc<Vec<Ptr>>) -> R<Self> {
        let mut all = Vec::with_capacity(of.len());
        for &at in of.iter() {
            let (Ok(x), Ok(y)) = (m.i32(at, 0x20, "obj+0x20 x"), m.i32(at, 0x24, "obj+0x24 y")) else { continue };
            let (w, h, wall) = (width(m, at)?, height(m, at)?, is_wall(m, at)?);
            let inset = if wall { 0 } else { inset(m, at)? * SUB };
            all.push(Footprint { at, x, y, w, h, inset, wall });
        }
        let mut by: Vec<Vec<Ptr>> = vec![Vec::new(); (SIDE * SIDE) as usize];
        for f in &all {
            f.subtiles().for_each(|(sx, sy)| by[(sy * SIDE + sx) as usize].push(f.at));
        }
        let ends = by.iter().scan(0, |n, v| {
            *n += v.len() as u32;
            Some(*n)
        }).collect();
        Ok(Footprints { of, all, ends, covers: by.into_iter().flatten().collect() })
    }

    /// The buildings whose inset footprint covers the whole subtile, None off the map.
    pub fn on(&self, sx: i32, sy: i32) -> Option<&[Ptr]> {
        if !(0..SIDE).contains(&sx) || !(0..SIDE).contains(&sy) {
            return None;
        }
        let i = (sy * SIDE + sx) as usize;
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        Some(&self.covers[start as usize..self.ends[i] as usize])
    }
}
