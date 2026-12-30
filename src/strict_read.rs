//! Strict mode for battle runs: reading an object the run created and then freed is a bug and stops the run, reporting
//! the object and what still refers to it. Objects created and freed within one sub-step are not tracked.
use super::image::Image;
use super::mem::{ADDR_MASK, Ptr};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

/// Freed reads kept per sub-step (the first ones; one is enough to stop)
const KEEP: usize = 16;
/// Of those, the ones that get a backtrace and a holder scan
const DETAILED: usize = 2;
const HOLDERS: usize = 12;

/// An object the run held at the end of some sub-step.
#[derive(Clone, Copy)]
struct Life {
    len: usize,
    pool: u8,
    gid: u32,
    data: u32,
    born: u32,
    /// the last sub-step that ended with it; None: held at the last look
    last: Option<u32>,
}

#[derive(Clone)]
struct Read {
    addr: Ptr,
    base: Ptr,
    what: String,
    detail: String,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static READS: RefCell<Vec<Read>> = const { RefCell::new(Vec::new()) };
    static LIVES: RefCell<BTreeMap<Ptr, Life>> = const { RefCell::new(BTreeMap::new()) };
    /// the sub-step of the last look
    static SEEN: Cell<u32> = const { Cell::new(0) };
    static SHELLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub fn enable(on: bool) {
    ON.with(|o| o.set(on));
    READS.with(|r| r.borrow_mut().clear());
    SHELLS.with(|s| s.borrow_mut().clear());
}

/// This thread's records, held by a battle while it is not being played.
#[derive(Clone, Default)]
pub struct Records {
    on: bool,
    reads: Vec<Read>,
    lives: BTreeMap<Ptr, Life>,
    seen: u32,
    shells: Vec<String>,
}

/// Moves the thread's records out and leaves it with none.
pub fn take() -> Records {
    Records { on: ON.take(), reads: READS.take(), lives: LIVES.take(), seen: SEEN.take(), shells: SHELLS.take() }
}

pub fn put(r: Records) {
    ON.set(r.on);
    READS.set(r.reads);
    LIVES.set(r.lives);
    SEEN.set(r.seen);
    SHELLS.set(r.shells);
}

pub fn on() -> bool {
    ON.with(Cell::get)
}

fn u64_at(b: &[u8], off: usize) -> u64 {
    b.get(off..off + 8).map_or(0, |w| u64::from_le_bytes(w.try_into().unwrap()))
}

/// GlobalID +0x30 and data GlobalID (+0x18) of a game object (pools 0..=5), else 0s.
fn ids(img: &Image, pool: u8, bytes: &[u8]) -> (u32, u32) {
    if pool > 5 || bytes.len() < 0x34 {
        return (0, 0);
    }
    let gid = u32::from_le_bytes(bytes[0x30..0x34].try_into().unwrap());
    (gid, img.defs.gid_at(u64_at(bytes, 0x18) & ADDR_MASK).unwrap_or(0))
}

/// Pools of game objects, whose removal clears some of their words.
const GAME_OBJECTS: [u8; 7] = [0, 1, 2, 3, 4, 5, 35];
/// Word ranges zeroed on removal, as [from, to).
const CLEARED: [(u64, u64); 5] = [(0x10, 0x18), (0x20, 0x28), (0x38, 0x100), (0x108, 0x110), (0x128, 0x130)];

/// Reads of the zeroed words of a freed game object return 0, as the game sees them until the slot is reused. Reuse is
/// not modelled.
pub fn shell(img: &Image, addr: Ptr, n: usize, what: &str) -> Option<u64> {
    if !on() {
        return None;
    }
    let addr = addr & ADDR_MASK;
    let base = LIVES.with(|l| {
        let l = l.borrow();
        let (&base, life) = l.range(..=addr).next_back()?;
        (addr < base + life.len as u64 && GAME_OBJECTS.contains(&life.pool)).then_some(base)
    })?;
    let off = addr - base;
    if img.objs.contains_key(&base) || !CLEARED.iter().any(|&(a, b)| off >= a && off + n as u64 <= b) {
        return None;
    }
    SHELLS.with(|s| s.borrow_mut().push(what.to_string()));
    Some(0)
}

/// The sub-step's reads served by `shell`, cleared.
pub fn take_shells() -> Vec<String> {
    SHELLS.with(|s| std::mem::take(&mut *s.borrow_mut()))
}

/// Notes a read of `addr` that no object of `img` (the read's image) holds, when it falls inside an object the run
/// held at an earlier sub-step's end.
pub fn note(img: &Image, addr: Ptr, what: &str) {
    if !on() {
        return;
    }
    let Some((base, life)) = LIVES.with(|l| {
        let l = l.borrow();
        let (&base, &life) = l.range(..=addr).next_back()?;
        (addr < base + life.len as u64 && !img.objs.contains_key(&base)).then_some((base, life))
    }) else {
        return;
    };
    let n = READS.with(|r| r.borrow().len());
    if n >= KEEP {
        return;
    }
    let detail = if n < DETAILED { format!("; holders {}", holders(img, base)) } else { String::new() };
    let detail = format!("pool {} gid {} data {}, born sub-step {}, last held at sub-step {}{detail}", life.pool,
                         life.gid, life.data, life.born, life.last.unwrap_or(SEEN.get()));
    READS.with(|r| r.borrow_mut().push(Read { addr, base, what: what.to_string(), detail }));
}

/// The aligned words of `img` that name `base`: holder pool, address, offset, and the holder's data GlobalID, else
/// that of the object its +0x8 word names (a component's owner; in a heap array, just its entry 1).
fn holders(img: &Image, base: Ptr) -> String {
    let mut out = Vec::new();
    for (&a, o) in img.objs.iter() {
        for off in (0..o.bytes.len().saturating_sub(7)).step_by(8) {
            if u64_at(&o.bytes, off) & ADDR_MASK != base {
                continue;
            }
            let own = ids(img, o.pool, &o.bytes).1;
            let at8 = img.objs.get(&(u64_at(&o.bytes, 8) & ADDR_MASK)).map_or(0, |w| ids(img, w.pool, &w.bytes).1);
            let data = if own != 0 { format!("data {own}") } else { format!("+0x8 names data {at8}") };
            out.push(format!("pool {} {a:#x} +{off:#x} ({data})", o.pool));
            if out.len() == HOLDERS {
                return out.join(", ") + ", …";
            }
        }
    }
    if out.is_empty() { "none in the read's image".into() } else { out.join(", ") }
}

/// Every object the run has held, kept in this thread (the battle's). A new one forgets the last run's.
#[derive(Clone)]
pub struct Freed {
    /// `Objs::moves` and the objects at the last look
    moves: Option<u64>,
    held: Vec<Ptr>,
}

impl Freed {
    pub fn new() -> Freed {
        LIVES.with(|l| l.borrow_mut().clear());
        Freed { moves: None, held: Vec::new() }
    }

    /// Takes in the image's objects at the end of sub-step `m`.
    pub fn see(&mut self, img: &Image, m: u32) {
        let before = SEEN.replace(m);
        if self.moves.replace(img.objs.moves()) == Some(img.objs.moves()) {
            return;
        }
        LIVES.with_borrow_mut(|l| {
            let mut held = self.held.iter().copied().peekable();
            let mut left = |a: Ptr| {
                l.get_mut(&a).expect("seen before").last = Some(before);
            };
            let mut new = Vec::new();
            for &a in img.objs.keys() {
                while let Some(gone) = held.next_if(|&h| h < a) {
                    left(gone);
                }
                if held.next_if_eq(&a).is_none() {
                    new.push(a);
                }
            }
            held.for_each(left);
            for a in new {
                let o = &img.objs[&a];
                let (gid, data) = ids(img, o.pool, &o.bytes);
                let life = Life { len: o.bytes.len(), pool: o.pool, gid, data, born: m, last: None };
                l.entry(a).and_modify(|l| l.last = None).or_insert(life);
            }
        });
        self.held.clear();
        self.held.extend(img.objs.keys());
    }

    /// The sub-step's reads inside an object seen before and gone now (the first one), cleared.
    pub fn take(&self, img: &Image) -> Option<String> {
        let reads = READS.with(|r| std::mem::take(&mut *r.borrow_mut()));
        reads.into_iter().find(|r| !img.objs.contains_key(&r.base)).map(|r| {
            format!("read of {:#x} (+{:#x} of freed {:#x}: {}): {}", r.addr, r.addr - r.base, r.base, r.detail, r.what)
        })
    }
}
