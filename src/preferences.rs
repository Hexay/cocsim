//! Preferred target data for recorded memory, which holds the pointers but not the data behind them. It is served from
//! the CSV data, so that pointer comparisons still work.
use super::image::Image;
use super::mem::{ADDR_MASK, Ptr, R};
use super::memory::{Memory, Overlay};
use std::collections::BTreeMap;

const CLASS_GID: u32 = 7_000_000;
const CLASS_BASE: Ptr = 0x00c1_a550_0000;
const STRIDE: u64 = 0x400;
const CLASS_WORDS: [u64; 3] = [0x370, 0x380, 0x388];
/// Base address for other table data, keyed by GlobalID, above any heap address.
pub(super) const DATA_BASE: Ptr = 1 << 52;
const UNHELD: u64 = 0xff << 48;

fn word(img: &Image, a: u64, n: usize) -> Option<u64> {
    img.holding(a).and_then(|(b, _, by)| {
        let o = usize::try_from(a - b).ok()?;
        (o + n <= by.len()).then(|| by[o..o + n].iter().rev().fold(0u64, |v, x| v << 8 | *x as u64))
    })
}

/// Maps each recorded preferred target address to the gid named in its owner's CSV row.
pub(super) fn pref_objects(img: &Image, overlay: &Overlay) -> BTreeMap<Ptr, u32> {
    let mut out = BTreeMap::new();
    for (a, o) in img.objs.of_pool(0) {
        if o.bytes.len() < 0x48 || o.bytes[0x34] & 2 == 0 {
            continue;
        }
        let combat = u64::from_le_bytes(o.bytes[0x40..0x48].try_into().unwrap()) & ADDR_MASK;
        let pt = word(img, combat + 0x230, 8).map_or(0, |w| w & ADDR_MASK);
        let def = word(img, a + 0x18, 8).map_or(0, |w| w & ADDR_MASK);
        let gid = img.defs.gid_at(def);
        let level = word(img, a + 0x140, 4).unwrap_or(0) as usize;
        let Some(levels) = gid.and_then(|g| overlay.prefs.get(&g)) else { continue };
        if pt != 0 && !levels.is_empty() {
            out.insert(pt, levels[level.min(levels.len() - 1)]);
        }
    }
    for (a, o) in img.objs.of_pool(0) {
        if o.bytes.len() < 0x60 || o.bytes[0x34] & 0x10 == 0 {
            continue;
        }
        let mov = u64::from_le_bytes(o.bytes[0x58..0x60].try_into().unwrap()) & ADDR_MASK;
        let order = word(img, mov + 0x170, 8).map_or(0, |w| w & ADDR_MASK);
        let Some(levels) = gid_at(img, *a).and_then(|g| overlay.move_prefs.get(&g)) else { continue };
        if order != 0 && !levels.is_empty() && !out.contains_key(&order) {
            let level = word(img, a + 0x140, 4).unwrap_or(0) as usize;
            out.insert(order, levels[level.min(levels.len() - 1)]);
        }
    }
    for (a, o) in img.objs.of_pool(PROJECTILE).filter(|(_, o)| o.bytes.len() >= 0x1e4) {
        let cls = u64::from_le_bytes(o.bytes[0x1d8..0x1e0].try_into().unwrap()) & ADDR_MASK;
        if cls != 0 && !out.contains_key(&cls) {
            if let Some(g) = shot_class(img, overlay, *a, &o.bytes) {
                out.insert(cls, g);
            }
        }
    }
    out
}

const PROJECTILE: u8 = 1;
const DMG_TARGET: u64 = 0x228;
const DMG_PCT: u64 = 0x230;
const PROJ_SHOT_CLASS: u64 = 0x10900;
const PROJ_SHOT_PCT: u64 = 0x10904;

fn gid_at(img: &Image, obj: Ptr) -> Option<u32> {
    let def = word(img, obj + 0x18, 8)? & ADDR_MASK;
    img.defs.gid_at(def)
}

/// The class pair of an ability's ProjectileOnActivation (Giant Arrow), from the projectile's own data.
fn ability_shot_class(overlay: &Overlay, proj_gid: u32, pct: i32) -> Option<u32> {
    let row = overlay.data.get(&proj_gid)?;
    let col = |off| row.get(&off).and_then(|v| v.first().copied());
    (col(PROJ_SHOT_PCT)? == pct as i64).then_some(col(PROJ_SHOT_CLASS)? as u32)
}

/// Finds the class of a recorded projectile whose class address no preferred target names, by matching the shot's
/// damage percent against the shooter's multipliers. Returns None when nothing matches.
fn shot_class(img: &Image, overlay: &Overlay, proj: Ptr, p: &[u8]) -> Option<u32> {
    let pct = i32::from_le_bytes(p[0x1e0..0x1e4].try_into().unwrap());
    if let Some(g) = gid_at(img, proj).and_then(|g| ability_shot_class(overlay, g, pct)) {
        return Some(g);
    }
    let src = u64::from_le_bytes(p[0x158..0x160].try_into().unwrap()) & ADDR_MASK;
    let so = img.objs.get(&src).filter(|o| o.pool == 0 && o.bytes.len() >= 0x48)?;
    let gid = gid_at(img, src)?;
    let level = word(img, src + 0x140, 4)? as usize;
    let combat = u64::from_le_bytes(so.bytes[0x40..0x48].try_into().unwrap()) & ADDR_MASK;
    if let Some(levels) = overlay.prefs.get(&gid).filter(|l| !l.is_empty()) {
        if word(img, combat + 0x238, 4).map(|v| v as i32) == Some(pct) {
            return Some(levels[level.min(levels.len() - 1)]);
        }
    }
    let col = |off| overlay.data.get(&gid)?.get(&off).filter(|v| !v.is_empty()).map(|v| v[level.min(v.len() - 1)]);
    let target = col(DMG_TARGET).filter(|&g| g != 0)?;
    (col(DMG_PCT)? == pct as i64).then_some(target as u32)
}

/// The GlobalID of a non-class `own_addr`.
pub fn own_addr_gid(a: Ptr) -> Option<u32> {
    let gid = a.checked_sub(DATA_BASE)? / STRIDE;
    (gid > 0 && gid < 1 << 28 && own_addr(gid as u32) == a).then_some(gid as u32)
}

/// The run's own address of data `gid` (setup/statics.rs): one per GlobalID, whatever asks for it.
pub fn own_addr(gid: u32) -> Ptr {
    if (CLASS_GID..CLASS_GID + 64).contains(&gid) {
        CLASS_BASE + (gid - CLASS_GID) as u64 * STRIDE
    } else {
        DATA_BASE + gid as u64 * STRIDE
    }
}

/// The address `img` already knows data `gid` by (a live pointer naming it, a head), else the run's own.
pub fn data_addr_in(img: &Image, overlay: &Overlay, gid: u32) -> Ptr {
    if gid == 0 {
        return 0;
    }
    let named = pref_objects(img, overlay).into_iter().find(|(_, g)| *g == gid).map(|(a, _)| a);
    named.or_else(|| img.defs.iter().find(|(_, h)| super::defs::head_gid(h) == Some(gid)).map(|(a, _)| *a))
        .unwrap_or(own_addr(gid))
}

impl Memory<'_> {
    /// The address of data `gid`: a recorded address that names it, else a synthetic one (classes only).
    pub(crate) fn data_addr(&self, gid: u32) -> Ptr {
        if gid == 0 {
            return 0;
        }
        self.prefs().iter().find(|(_, g)| **g == gid).map_or(own_addr(gid), |(a, _)| *a)
    }

    /// Turns a served ability row's pointer to table data into an address whose words and comparisons can be
    /// answered.
    pub(super) fn unheld_data(&self, v: u64) -> Option<Ptr> {
        let gid = v & !UNHELD;
        (v & UNHELD == UNHELD && (1_000_000..1 << 32).contains(&gid)).then(|| self.data_addr(gid as u32))
    }

    /// Returns (base, gid) of the served data object holding `addr`.
    pub(super) fn pref_at(&self, addr: Ptr) -> Option<(Ptr, u32)> {
        if let Some((b, g)) = self.prefs().range(..=addr).next_back() {
            if addr - b < STRIDE {
                return Some((*b, *g));
            }
        }
        if (DATA_BASE..DATA_BASE + (1 << 32) * STRIDE).contains(&addr) {
            let g = (addr - DATA_BASE) / STRIDE;
            return Some((DATA_BASE + g * STRIDE, g as u32));
        }
        (CLASS_BASE..CLASS_BASE + 64 * STRIDE).contains(&addr)
            .then(|| (addr - (addr - CLASS_BASE) % STRIDE, CLASS_GID + ((addr - CLASS_BASE) / STRIDE) as u32))
    }

    /// Words of PreferredTarget / class objects, and BuildingData class words as class addresses (None: not one).
    pub(super) fn pref_word(&self, addr: Ptr, what: &str) -> Option<R<u64>> {
        let (gid, off) = match self.pref_at(addr) {
            Some((b, g)) => (g, addr - b),
            None => {
                let (b, gid) = self.img.defs.before(addr)?;
                let off = addr - b;
                if !CLASS_WORDS.contains(&off) {
                    return None;
                }
                (gid, off)
            }
        };
        if off == 0x18 {
            return Some(Ok(gid as u64));
        }
        let row = self.overlay.bdata.get(&gid);
        let v = row.and_then(|r| r.get(&off)).copied();
        Some(match v {
            Some(v) if CLASS_WORDS.contains(&off) || off == 0x80 => Ok(self.data_addr(v as u32)),
            Some(v) => Ok(v as u64),
            // an own head's data: its per-level columns follow in `raw`, which stops when they lack the word too
            None if self.img.defs.contains_key(&(addr - off)) && self.overlay.data.contains_key(&gid) => return None,
            None => super::mem::missing(format!("{what} (no overlay word for data gid {gid})")),
        })
    }
}
