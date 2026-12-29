//! Allocates every object, component and buffer at a fresh address and records what asked for it, so states can be
//! compared by structure.
use super::alloc::{Alloc, pool_len};
use crate::char_ctor::HeapWords;
use crate::mem::{ADDR_MASK, Ptr};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// Objects asked for by pool + GlobalID.
pub const OBJ_BASE: Ptr = 0x5e00_0000_0000;
/// Start of the address range for buffers, components and static data.
pub const HEAP_BASE: Ptr = 0x5f00_0000_0000;
const STRIDE: u64 = 0x1000;
/// heap answers carry a pointer tag, as the client's do: a caller that masks it stores the bare address
pub const TAG: u64 = 0xb4 << 56;

#[derive(Clone, Copy, Debug)]
pub struct Made {
    pub pool: u8,
    pub len: usize,
}

#[derive(Clone, Default)]
struct State {
    objects: usize,
    buffers: u64,
    by_key: HashMap<(u8, u32), Ptr>,
    made: BTreeMap<Ptr, Made>,
    /// slot address → the tagged answer stored there
    slots: BTreeMap<Ptr, u64>,
}

#[derive(Clone, Default)]
pub struct PoolAlloc {
    st: RefCell<State>,
}

/// objects and buffers the load makes at most
const LATE: usize = 1 << 20;

impl PoolAlloc {
    /// For objects that join after the load (the 7080 reveal): above every address the load's allocator gives, as the
    /// client's slabs put them (candidate order follows the hitpoint addresses, gather_lists.rs `emulated_team`).
    pub fn late() -> Self {
        let st = State { objects: LATE, buffers: LATE as u64, ..Default::default() };
        PoolAlloc { st: RefCell::new(st) }
    }

    fn answer(&self, at: Ptr) -> u64 {
        if let Some(&v) = self.st.borrow().slots.get(&at) {
            return v;
        }
        let mut st = self.st.borrow_mut();
        st.buffers += 1;
        let v = TAG | (HEAP_BASE + STRIDE * st.buffers);
        st.slots.insert(at, v);
        v
    }

    fn register(&self, a: Ptr, pool: u8) -> Option<(Ptr, usize)> {
        let m = *self.st.borrow_mut().made.entry(a).or_insert(Made { pool, len: pool_len(pool) });
        (m.pool == pool).then_some((a, m.len))
    }
}

impl Alloc for PoolAlloc {
    fn object(&self, pool: u8, gid: u32) -> Option<(Ptr, usize)> {
        let known = self.st.borrow().by_key.get(&(pool, gid)).copied();
        let a = known.unwrap_or_else(|| {
            let mut st = self.st.borrow_mut();
            st.objects += 1;
            let a = OBJ_BASE + STRIDE * st.objects as u64;
            st.by_key.insert((pool, gid), a);
            a
        });
        self.register(a, pool)
    }

    fn child(&self, owner: Ptr, off: u64, pool: u8) -> Option<(Ptr, usize)> {
        let a = self.answer(owner + off) & ADDR_MASK;
        self.register(a, pool)
    }

    fn heap(&self, at: Ptr) -> Option<u64> {
        Some(self.answer(at & ADDR_MASK))
    }

    fn words(&self) -> &dyn HeapWords {
        self
    }

    fn fix(&self, slots: Vec<(Ptr, u64)>) {
        self.st.borrow_mut().slots.extend(slots);
    }
}

impl HeapWords for PoolAlloc {
    fn word(&self, a: Ptr) -> Option<u64> {
        Some(self.answer(a & ADDR_MASK))
    }
}
