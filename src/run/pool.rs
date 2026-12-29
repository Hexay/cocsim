//! Gives every new object and buffer a fresh address that is never reused.
use super::alloc::{Ask, BUNKER_SLOT, BirthAlloc, CHARACTER, head_of};
use super::birth::load_delta;
use super::bunker::slot_record;
use super::portal::Payload;
use crate::bunker::Slot;
use crate::char_ctor::{Born, HeapWords};
use crate::image::{Image, Obj};
use crate::mem::{ADDR_MASK, Ptr};
use crate::modifier_ctor::AbilitySlot;
use crate::memory::Overlay;
use crate::setup::alloc::pool_len;
use crate::setup::pool_alloc::TAG;
use crate::setup::statics::OwnStatics;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// objects / heap buffers: above setup/pool_alloc.rs's, below the client heap
const OBJECTS: Ptr = 0x5e80_0000_0000;
const BUFFERS: Ptr = 0x5f80_0000_0000;
const STRIDE: u64 = 0x1000;
const SLOTS: u8 = 40;
const HEROES: u32 = 28;
/// Overlay column holding the housing space.
const HOUSING: u64 = 0x10500;

#[derive(Clone)]
pub struct PoolBirths {
    own: OwnStatics,
    /// the attacker's Clan Castle units, which a siege machine carries
    payload: Payload,
    made: Cell<u64>,
    /// slot address → the answer it got
    words: RefCell<HashMap<Ptr, u64>>,
    abilities: RefCell<HashMap<Ptr, Vec<AbilitySlot>>>,
}

/// A heap buffer this allocator answered.
pub(super) fn is_buffer(w: u64) -> bool {
    (w & ADDR_MASK) >> 32 == BUFFERS >> 32 || (w & ADDR_MASK) >> 32 == (BUFFERS >> 32) - 1
}

impl PoolBirths {
    pub fn new(own: OwnStatics, payload: Payload) -> Self {
        PoolBirths { own, payload, made: Cell::new(0), words: RefCell::default(), abilities: RefCell::default() }
    }

    fn fresh(&self, base: Ptr) -> Ptr {
        self.made.set(self.made.get() + 1);
        base + STRIDE * self.made.get()
    }

    fn ability(&self, img: &Image, gid: u32) -> Option<AbilitySlot> {
        let at = self.fresh(OBJECTS);
        Some(AbilitySlot { at, data: head_of(img, gid)?, gid })
    }
}

impl HeapWords for PoolBirths {
    fn word(&self, a: Ptr) -> Option<u64> {
        if let Some(&w) = self.words.borrow().get(&a) {
            return Some(w);
        }
        let w = TAG | self.fresh(BUFFERS);
        self.words.borrow_mut().insert(a, w);
        Some(w)
    }

    fn row(&self, _: Ptr, gid: u32, lvl: i32) -> Option<u64> {
        self.own.row(gid, lvl)
    }
}

impl BirthAlloc for PoolBirths {
    fn object(&self, img: &Image, overlay: &Overlay, ask: Ask) -> Option<Born<'_>> {
        let delta = load_delta(img)?;
        let part = || if ask.pool == CHARACTER { self.fresh(OBJECTS) } else { 0 };
        let b = Born { ch: self.fresh(OBJECTS), combat: part(), hp: part(), mov: part(), heap10: self.fresh(BUFFERS),
                       delta, dump: self };
        if ask.pool == CHARACTER {
            let mut w = self.words.borrow_mut();
            w.extend(self.own.char_slots(img, overlay, ask.data, b.combat, b.mov));
            // Heroes have no object at this hitpoint field.
            if ask.data / 1_000_000 == HEROES {
                w.insert(b.hp + 0x48, 0);
            }
            w.insert(b.hp + 0x50, 0);
            w.insert(b.ch + BUNKER_SLOT, self.fresh(OBJECTS));
        }
        Some(b)
    }

    fn abilities(&self, img: &Image, ch: Ptr, gids: &[u32]) -> Vec<AbilitySlot> {
        let mut all = self.abilities.borrow_mut();
        let have = all.entry(ch).or_default();
        for &g in gids {
            if have.iter().filter(|s| s.gid == g).count() < gids.iter().filter(|&&x| x == g).count() {
                have.extend(self.ability(img, g));
            }
        }
        have.clone()
    }

    fn granted(&self, img: &Image, gid: u32) -> Option<AbilitySlot> {
        self.ability(img, gid)
    }

    fn bunker(&self, ch: Ptr) -> Option<Ptr> {
        self.words.borrow().get(&(ch + BUNKER_SLOT)).copied()
    }

    fn len(&self, pool: u8) -> usize {
        pool_len(pool)
    }

    /// The attacker's Clan Castle units, ordered by housing space, id and level.
    fn slots(&self, img: &Image, overlay: &Overlay) -> Option<Obj> {
        let housing = |g: u32, l: i32| overlay.data.get(&g).and_then(|r| r.get(&HOUSING))
            .and_then(|v| v.get(l.max(0) as usize).or(v.last()).copied()).unwrap_or(0);
        let mut units = self.payload.units.clone();
        units.sort_by_key(|&(g, l, _)| (housing(g, l), g, l));
        let slots: Vec<Slot> = units.iter()
            .filter_map(|&(g, level, count)| Some(Slot { data: head_of(img, g)?, level, count })).collect();
        let mut rec = slot_record(&slots);
        rec.bytes.resize(pool_len(SLOTS).max(rec.bytes.len()), 0);
        Some(rec)
    }

    fn summon_list(&self, parent: Ptr, cap: i32) -> Option<u64> {
        // grown: a new buffer per capacity
        let key = (parent + 0x158) | (cap as u64) << 48;
        self.word(key)
    }
}
