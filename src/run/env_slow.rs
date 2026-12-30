//! Timed effect lists on units: slows and shields, with how they are added, ticked and read. Each entry has a value, an
//! end time and a delay.
use crate::image::{Image, Obj};
use crate::mem::Ptr;

pub const SLOW_LIST: u8 = 36;
pub const HP_LIST: u8 = 41;
const LEN: usize = 0xd0;
const MAX: usize = 16;
/// obj +0x108 status list: the client's effect pointer; a run's own list has no address, any non-zero marks it.
const STATUS: usize = 0x108;
/// hp+0x68 list: (cap, count) words of the value / end / delay arrays
const HP_ARRAYS: [usize; 3] = [0x70, 0x80, 0x90];

#[derive(Clone, Copy)]
pub struct SlowAdd {
    pub obj: Ptr,
    pub pct: i32,
    pub ticks: i32,
    pub delay: i32,
    /// the hp+0x68 list of the Hitpoint `obj`, else the status list of the object
    pub hp: bool,
    pub clear: bool,
}

impl SlowAdd {
    pub fn clear(obj: Ptr, hp: bool) -> Self {
        SlowAdd { obj, pct: 0, ticks: 0, delay: 0, hp, clear: true }
    }
}

/// Gives a newly built child a shield. Only a merge passes a positive duration.
pub(super) fn birth_shield(img: &mut Image, hp: Ptr, ms: i32) {
    if ms > 0 {
        apply_slows(img, vec![SlowAdd { obj: hp, pct: 100, ticks: ms / 64, delay: 0, hp: true, clear: false }]);
    }
}

fn rd(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

fn wr(b: &mut [u8], o: usize, v: i32) {
    b[o..o + 4].copy_from_slice(&v.to_le_bytes());
}

pub fn entries(b: &[u8]) -> Vec<[i32; 3]> {
    let n = rd(b, 0).clamp(0, MAX as i32) as usize;
    (0..n).map(|i| [rd(b, 0x10 + 12 * i), rd(b, 0x14 + 12 * i), rd(b, 0x18 + 12 * i)]).collect()
}

/// The largest value among the entries whose delay has run out.
pub fn live_max(b: &[u8]) -> i32 {
    entries(b).iter().filter(|e| e[2] < 1).map(|e| e[0]).fold(0, i32::max)
}

fn store(b: &mut [u8], es: &[[i32; 3]]) {
    b[..LEN].fill(0);
    for k in 0..3 {
        wr(b, 4 * k, es.len() as i32);
    }
    for (i, e) in es.iter().enumerate() {
        for (k, v) in e.iter().enumerate() {
            wr(b, 0x10 + 12 * i + 4 * k, *v);
        }
    }
}

fn record(img: &Image, key: u64, pool: u8) -> Option<&Obj> {
    img.synth.get(&key).filter(|o| o.pool == pool && o.bytes.len() >= LEN)
}

/// Marks the status pointer of a new status list; false when the owner is gone.
fn owner_ready(img: &mut Image, a: &SlowAdd) -> bool {
    let Some(o) = img.objs.get(&a.obj) else { return false };
    if a.hp {
        return o.bytes.len() >= 0x98;
    }
    let Some(w) = o.bytes.get(STATUS..STATUS + 8) else { return false };
    if w.iter().all(|&x| x == 0) {
        img.rewrite(a.obj, |b| b[STATUS..STATUS + 8].copy_from_slice(&(a.obj | 4).to_le_bytes()));
    }
    true
}

/// A full list grows to at least 5 entries, or double its capacity.
fn hp_counts(img: &mut Image, hp: Ptr, n: usize, appended: bool) {
    img.rewrite(hp, |b| {
        for at in HP_ARRAYS {
            let cap = rd(b, at);
            if appended && n as i32 - 1 == cap {
                let grown = if cap * 2 != 0 { cap * 2 } else { 5 };
                wr(b, at, grown.max(cap));
            }
            wr(b, at + 4, n as i32);
        }
    });
}

/// An entry of the same value is moved to the end with the shorter delay and later end, and a different value gets its
/// own entry. True when a new entry was added.
pub fn add_entry(b: &mut [u8], a: &SlowAdd) -> bool {
    let mut es = entries(b);
    let end = a.delay.wrapping_add(a.ticks);
    let mut e = [a.pct, end, a.delay];
    let merged = es.iter().position(|x| x[0] == a.pct).map(|i| {
        let old = es.remove(i);
        e = [a.pct, old[1].max(end), old[2].min(a.delay)];
    });
    if es.len() < MAX {
        es.push(e);
    }
    store(b, &es);
    merged.is_none()
}

/// The list including slows queued earlier in this pass, since a slow takes effect at once. None when there is neither
/// a list nor an add.
pub fn with_queued<'a>(rec: Option<&[u8]>, adds: impl Iterator<Item = &'a SlowAdd>) -> Option<Vec<u8>> {
    let mut out = rec.map(<[u8]>::to_vec);
    for a in adds {
        let b = out.get_or_insert_with(|| vec![0; LEN]);
        if a.clear { store(b, &[]) } else { _ = add_entry(b, a) }
    }
    out
}

/// Drops entries that have ended and counts down the rest.
pub fn tick_entries(b: &mut [u8]) {
    let es = ticked(b);
    store(b, &es);
}

/// The entries as `tick_entries` leaves them.
pub fn ticked(b: &[u8]) -> Vec<[i32; 3]> {
    entries(b).into_iter().filter(|e| e[1] > 0).map(|[p, end, d]| [p, end - 1, d.max(1) - 1]).collect()
}

pub fn new_record(pool: u8) -> Obj {
    Obj::new(pool, vec![0; LEN])
}

pub fn apply_slows(img: &mut Image, adds: Vec<SlowAdd>) {
    for a in adds {
        if a.clear {
            clear_list(img, &a);
            continue;
        }
        if !owner_ready(img, &a) {
            continue;
        }
        let pool = if a.hp { HP_LIST } else { SLOW_LIST };
        // a list with entries but no record stays unknown: its readers stop (env_hit.rs `reduction_max`)
        if a.hp && hp_list(img, a.obj).is_none() && img.objs.get(&a.obj).is_some_and(|o| rd(&o.bytes, 0x74) > 0) {
            continue;
        }
        let rec = img.synth.get_or_insert_with(a.obj | 4, ||new_record(pool));
        if rec.pool != pool || rec.bytes.len() < LEN {
            continue;
        }
        let appended = add_entry(&mut rec.bytes, &a);
        let n = entries(&rec.bytes).len();
        if a.hp {
            hp_counts(img, a.obj, n, appended);
        }
    }
}

fn clear_list(img: &mut Image, a: &SlowAdd) {
    let pool = if a.hp { HP_LIST } else { SLOW_LIST };
    if let Some(rec) = img.synth.get_mut(&(a.obj | 4)).filter(|o| o.pool == pool && o.bytes.len() >= LEN) {
        store(&mut rec.bytes, &[]);
    }
    if a.hp {
        hp_counts(img, a.obj, 0, false);
    }
}

pub fn tick_slows(img: &mut Image) {
    let owners: Vec<(u64, u8)> = img.synth.iter().filter(|(_, o)| matches!(o.pool, SLOW_LIST | HP_LIST))
        .map(|(k, o)| (*k & !7, o.pool)).collect();
    for (o, pool) in owners {
        let live = match pool {
            SLOW_LIST => img.objs.get(&o).and_then(|x| x.bytes.get(STATUS..STATUS + 8))
                .is_some_and(|w| w.iter().any(|&b| b != 0)),
            _ => img.objs.contains_key(&o),
        };
        if !live || record(img, o | 4, pool).is_none() {
            continue;
        }
        let rec = img.synth.get_mut(&(o | 4)).unwrap();
        tick_entries(&mut rec.bytes);
        let n = entries(&rec.bytes).len();
        if pool == HP_LIST {
            hp_counts(img, o, n, false);
        }
    }
}

/// The hp+0x68 record of `hp` when it holds as many entries as the count word +0x74.
pub fn hp_list(img: &Image, hp: Ptr) -> Option<&Obj> {
    let n = img.objs.get(&hp).filter(|o| o.bytes.len() >= 0x78).map(|o| rd(&o.bytes, 0x74))?;
    record(img, hp | 4, HP_LIST).filter(|r| entries(&r.bytes).len() as i32 == n)
}
