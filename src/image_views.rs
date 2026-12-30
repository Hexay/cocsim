//! What an image keeps of what was read from its objects, so that a step need not read it again, and the stores that
//! drop it: every store into an object goes through `Image::poke`, `set_i32` or `lay`, or through `Objs::get_mut`,
//! whose count the views compare.
use super::image::{Image, Obj};
use super::data_names::{self, Names, Roster};
use super::bytes::Bytes;
use super::fast_hash::FastMap;
use super::footprints::Footprints;
use super::mem::{ADDR_MASK, Mem, R};
use super::memory::ability_ptrs;
use super::shot_object::run_list_of;
use super::statics::Statics;
use super::tile_map::TileMap;
use super::unit_lists::UnitLists;
use super::writes::{Patch, Writes};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

#[derive(Default, Clone)]
pub struct Views {
    footprints: RefCell<Option<Arc<Footprints>>>,
    /// tile_map.rs
    pub(super) tile_map: RefCell<Option<Arc<TileMap>>>,
    names: RefCell<Option<Rc<Names>>>,
    roster: RefCell<Option<Arc<Roster>>>,
    units: RefCell<Option<Rc<UnitLists>>>,
    statics: Statics,
    /// (`synth`'s stamp, ability component → key of its first AbilityList record)
    ability_lists: RefCell<(Option<u64>, Arc<FastMap<u64, u64>>)>,
}

const ABILITY_LIST: u8 = 37;
const BUILDING: u8 = 3;
/// data pointer and position of a GameObject
const PLACED: std::ops::Range<u64> = 0x18..0x28;

impl Image {
    /// Drops what was read from the bytes just stored, at `offs` of an object of `pool`.
    pub(super) fn stored(&mut self, pool: u8, mut offs: impl Iterator<Item = u64> + Clone) {
        if pool == BUILDING && offs.clone().any(|o| PLACED.contains(&o)) {
            self.views.footprints.take();
        }
        if offs.clone().any(|o| Roster::read_from(pool, o)) {
            self.views.roster.take();
        }
        if offs.any(|o| data_names::read_from(pool, o)) {
            self.views.names.take();
            self.views.units.take();
        }
    }

    /// Rewrites the object at `k` through `f`; false: there is none.
    pub fn rewrite(&mut self, k: u64, f: impl FnOnce(&mut [u8])) -> bool {
        let Some((base, o)) = self.objs.holding_mut(k).filter(|(b, _)| *b == k) else { return false };
        let was = o.bytes.clone();
        f(&mut o.bytes);
        let (pool, now) = (o.pool, o.bytes.clone());
        self.stored(pool, (0..now.len() as u64).filter(|&i| was[i as usize] != now[i as usize]));
        debug_assert_eq!(base, k);
        true
    }

    pub(super) fn statics(&self) -> &Statics {
        &self.views.statics
    }

    /// The lists the passes walk.
    pub fn units(&self) -> Rc<UnitLists> {
        if let Some(u) = self.views.units.borrow().as_ref().filter(|u| u.fits(&self.objs, &self.defs)) {
            return u.clone();
        }
        let u = Rc::new(UnitLists::new(&self.objs, &self.defs));
        *self.views.units.borrow_mut() = Some(u.clone());
        u
    }

    /// Stores a word of one object.
    pub fn set_i32(&mut self, a: u64, v: i32) {
        if let Some((base, o)) = self.objs.holding_mut(a) {
            o.bytes[(a - base) as usize..(a - base) as usize + 4].copy_from_slice(&v.to_le_bytes());
            let pool = o.pool;
            self.stored(pool, a - base..a - base + 4);
        }
    }

    /// `poke` for a line of stores; the mask of the bytes an object holds.
    pub fn lay(&mut self, p: &Patch) -> u64 {
        let at = p.at & ADDR_MASK;
        let (first, last) = (p.mask.trailing_zeros() as u64, 63 - p.mask.leading_zeros() as u64);
        let whole = run_list_of(at).is_none() && run_list_of(at + last).is_none();
        let held = self.objs.at(at + first).filter(|_| whole).map(|i| (i, self.objs.key(i)));
        if let Some((i, base)) = held.filter(|&(i, b)| at + last - b < self.objs.nth(i).bytes.len() as u64) {
            // storing what is there already must not make this copy's own object
            let old = &self.objs.nth(i).bytes;
            let differ = p.offsets().filter(|&k| old[(at + k as u64 - base) as usize] != p.bytes[k]).fold(0, |m, k| m | 1 << k);
            if differ == 0 {
                return p.mask;
            }
            let o = self.objs.touch(i);
            let (pool, to) = (o.pool, &mut *o.bytes);
            let changed = Patch { mask: differ, ..*p };
            for k in changed.offsets() {
                to[(at + k as u64 - base) as usize] = p.bytes[k];
            }
            self.stored(pool, changed.offsets().map(|k| at + k as u64 - base));
            return p.mask;
        }
        p.offsets().filter(|&i| self.poke(p.at + i as u64, p.bytes[i])).fold(0, |m, i| m | 1 << i)
    }

    /// Every store of a stage onto its own address, those under `high` included.
    pub fn lay_all(&mut self, writes: &Writes, high: u64) {
        for mut p in writes.patches() {
            p.at &= !high;
            self.lay(&p);
        }
    }

    /// The buildings' footprints, read through `m` (a view of this image) when they changed.
    pub fn footprints(&self, m: &mut impl Mem) -> R<Arc<Footprints>> {
        let of = self.objs.pool(BUILDING);
        if let Some(f) = self.views.footprints.borrow().as_ref().filter(|f| Arc::ptr_eq(&f.of, &of)) {
            return Ok(f.clone());
        }
        let f = Arc::new(Footprints::read(m, of)?);
        *self.views.footprints.borrow_mut() = Some(f.clone());
        Ok(f)
    }

    /// The AbilityList record (+8: its component) of ability component `comp`.
    pub fn ability_list(&self, comp: u64) -> Option<&Obj> {
        let stamp = Some(self.synth.stamp());
        let read = || {
            let mut of = FastMap::default();
            for (k, o) in self.synth.of_pool(ABILITY_LIST).filter(|(_, o)| o.bytes.len() >= 0x10) {
                of.entry(u64::from_le_bytes(o.bytes[8..16].try_into().unwrap()) & ADDR_MASK).or_insert(*k);
            }
            of
        };
        if self.views.ability_lists.borrow().0 != stamp {
            *self.views.ability_lists.borrow_mut() = (stamp, Arc::new(read()));
        }
        let key = self.views.ability_lists.borrow().1.get(&comp).copied()?;
        self.synth.get(&key)
    }

    /// `UnitLists::properties`; a component is left out when a word is not in the image.
    pub fn properties(&self) -> FastMap<u64, (Bytes, u128)> {
        let word = |a: u64| self.holding(a).and_then(|(b, _, by)| Some(u64::from_le_bytes(*by.get(((a & ADDR_MASK) - b) as usize..)?.first_chunk()?)));
        let of = |o: &Obj| ability_ptrs(o).try_fold(0u128, |all, ab| {
            let data = word(ab + 0x18)? & ADDR_MASK;
            Some(all | word(data + 0xe0)? as u128 | (word(data + 0xe8)? as u128) << 64)
        });
        let comps = self.synth.of_pool(ABILITY_LIST).filter(|(_, o)| o.bytes.len() >= 0x10)
            .map(|(_, o)| u64::from_le_bytes(o.bytes[8..16].try_into().unwrap()) & ADDR_MASK);
        comps.filter_map(|c| self.ability_list(c).and_then(|o| Some((c, (o.bytes.clone(), of(o)?))))).collect()
    }

    /// The characters and buildings with hitpoints; None: one lacks its component or a building its data.
    pub fn roster(&self, m: &mut impl Mem) -> Option<Arc<Roster>> {
        let mut walls = || self.footprints(m).ok().map(|f| f.all.iter().filter(|f| f.wall).map(|f| f.at).collect());
        if let Some(r) = self.views.roster.borrow().as_ref().filter(|r| r.fits(&self.objs)) {
            return Some(r.clone());
        }
        let walls = walls()?;
        let r = Arc::new(Roster::read(&self.objs, walls)?);
        *self.views.roster.borrow_mut() = Some(r.clone());
        Some(r)
    }

    /// What the data addresses in the objects name.
    pub fn names(&self) -> Rc<Names> {
        let stamp = self.objs.stamp();
        if let Some(n) = self.views.names.borrow().as_ref().filter(|n| n.stamp == stamp && n.defs.same(&self.defs)) {
            return n.clone();
        }
        let n = Rc::new(Names { stamp, defs: self.defs.clone(), ..Default::default() });
        *self.views.names.borrow_mut() = Some(n.clone());
        n
    }
}
