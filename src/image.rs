//! Reads a recorded stream of game memory into a memory image, one sample at a time. `Stream::next` returns a sample's
//! call records before applying its object changes, so the caller first sees the state after the previous sub-step.
use super::bytes::Bytes;
use super::image_views::Views;
use super::mem::ADDR_MASK;
use super::objs::Objs;
use super::run_list::blocks_of;
use super::watch::Watch;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Pool of lists that only this run allocates.
pub const RUN_HEAP: u8 = 40;

pub mod kind {
}

#[derive(Clone)]
pub struct Obj {
    pub pool: u8,
    pub bytes: Bytes,
}

impl Obj {
    pub fn new(pool: u8, bytes: Vec<u8>) -> Self {
        Obj { pool, bytes: bytes.into() }
    }
}

/// A wall's cached tile cost and its state at the last sub-step. The stream does not record it.
#[derive(Clone, Copy, PartialEq)]
pub struct WallCost {
    pub selected: bool,
    pub jumped: bool,
    pub hp: i32,
    pub cost: i32,
}

/// Recorded objects sit at their real addresses and synthetic records, marked by the low 3 bits, are kept apart. Each
/// copy of the image owns its wall price history.
#[derive(Default, Clone)]
pub struct Image {
    pub objs: Objs,
    pub synth: Objs,
    pub defs: super::defs::Defs,
    pub wall_costs: Arc<BTreeMap<u64, Option<WallCost>>>,
    /// the walls of `wall_costs`, made from this building list (walk_map.rs `follow_walls`)
    pub(super) wall_watch: Option<(Arc<Vec<u64>>, Watch)>,
    pub(super) paths: std::cell::RefCell<super::astar::cache::PathCache>,
    pub(super) repriced: std::cell::RefCell<BTreeMap<u64, i32>>,
    pub(super) views: Views,
}

impl Image {
    /// Returns (object start, pool, bytes) of the object holding `addr`. Data definition heads have pool 255.
    pub fn holding(&self, addr: u64) -> Option<(u64, u8, &[u8])> {
        let a = addr & ADDR_MASK;
        if let Some((b, o)) = self.objs.holding(a) {
            return Some((b, o.pool, &o.bytes));
        }
        self.defs.holding(a).map(|(b, d)| (b, 255, d))
    }

    pub fn byte(&self, addr: u64) -> Option<u8> {
        let (base, _, b) = self.holding(addr)?;
        Some(b[((addr & ADDR_MASK) - base) as usize])
    }

    /// Returns false when no recorded object holds `addr`. Data definition heads cannot be written.
    pub fn poke(&mut self, addr: u64, b: u8) -> bool {
        let a = addr & ADDR_MASK;
        for (l, n) in blocks_of(a) {
            if !self.objs.contains_key(&l) {
                self.objs.insert(l, Obj::new(RUN_HEAP, vec![0; n]));
            }
        }
        let Some((base, o)) = self.objs.holding_mut(a) else { return false };
        o.bytes[(a - base) as usize] = b;
        let pool = o.pool;
        self.stored(pool, std::iter::once(a - base));
        true
    }
}
