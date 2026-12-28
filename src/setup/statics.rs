//! The static data a simulated battle uses: one header per data id, with its values served from the overlay.
use super::alloc::Statics;
use crate::image::Image;
use crate::defs::{Defs, head_gid};
use crate::guardian::GID_BASE;
use crate::mem::{ADDR_MASK, Ptr};
use crate::memory::Overlay;
use crate::preferences::{data_addr_in, own_addr};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

const HEAD_LEN: usize = 0x40;
const ITEMS: Ptr = 0x58_0000_0000_0000;
/// Kept apart from the address range of the station ability rows.
const ROWS: Ptr = 0x66_0000_0000_0000;
const ROW_STRIDE: u64 = 0x800;
const LEVELS: u64 = 0x40;
pub const ABILITY_BASE: u32 = 86_000_000;
/// the smallest GlobalID of a logic table
const MIN_GID: u32 = 1_000_000;

#[derive(Clone, Default)]
pub struct OwnStatics {
    defs: Defs,
    /// ability GlobalID → level count
    levels: HashMap<u32, usize>,
}

/// The AttackerItemData of the combat at `combat`.
pub fn item_at(combat: Ptr) -> Ptr {
    ITEMS | (combat & 0xffff_ffff_ffff)
}

fn row_addr(gid: u32, level: usize) -> Ptr {
    ROWS + ((gid - ABILITY_BASE) as u64 * LEVELS + level as u64) * ROW_STRIDE
}

/// (ability GlobalID, level index) of an own row's address.
pub fn row_of(a: Ptr) -> Option<(u32, usize)> {
    let n = a.checked_sub(ROWS).filter(|_| a >> 48 == ROWS >> 48)? / ROW_STRIDE;
    Some((ABILITY_BASE + (n / LEVELS) as u32, (n % LEVELS) as usize))
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect()
}

impl OwnStatics {
    /// `v`: the `.statics.json` of the overlay's content version.
    pub fn new(v: &Value, overlay: &Overlay) -> OwnStatics {
        let mut defs = BTreeMap::new();
        let mut levels = HashMap::new();
        for (gid, rows) in v["rows"].as_object().into_iter().flatten() {
            let (gid, rows) = (gid.parse().unwrap_or(0), rows.as_array().map_or(&[][..], |r| r));
            levels.insert(gid, rows.len());
            for (i, r) in rows.iter().enumerate() {
                defs.insert(row_addr(gid, i), unhex(r.as_str().unwrap_or("")));
            }
        }
        let gids = overlay.data.keys().chain(overlay.bdata.keys()).chain(levels.keys());
        // no object holds a GuardianData or BuildingVariantData: their rows are read by GlobalID (guardian.rs, variant.rs)
        let unheld = [GID_BASE / MIN_GID, super::variant::TABLE];
        for &gid in gids.filter(|&&g| g >= MIN_GID && !unheld.contains(&(g / MIN_GID))) {
            defs.entry(own_addr(gid)).or_insert_with(|| {
                let mut h = vec![0u8; HEAD_LEN];
                h[0x18..0x1c].copy_from_slice(&gid.to_le_bytes());
                h
            });
        }
        OwnStatics { defs: defs.into_iter().collect(), levels }
    }

    /// The level row of ability `gid`; a level past the table is its last row.
    pub fn row(&self, gid: u32, level: i32) -> Option<Ptr> {
        let n = *self.levels.get(&gid)?;
        (n > 0).then(|| row_addr(gid, (level.max(0) as usize).min(n - 1)))
    }

    /// Adds to `img` any data headers it lacks, and the ability level rows.
    pub fn seed(&self, img: &mut Image) {
        if img.defs.is_empty() {
            img.defs = self.defs.clone();
            return;
        }
        let known: std::collections::HashSet<u32> = img.defs.values().filter_map(|h| head_gid(h)).collect();
        for (a, h) in self.defs.iter() {
            if row_of(*a).is_some() || head_gid(h).is_none_or(|g| !known.contains(&g)) {
                img.defs.entry(*a).or_insert_with(|| h.clone());
            }
        }
    }

    /// The data pointers a character's ctors copy: combat +0x18 AttackerItemData, combat +0x230 PreferredTarget and
    /// movement +0x170 PreferredMovementTarget (null without one; both are the same at every level).
    pub fn char_slots(&self, img: &Image, overlay: &Overlay, gid: u32, combat: Ptr, mov: Ptr) -> Vec<(Ptr, u64)> {
        let first = |m: &HashMap<u32, Vec<u32>>| m.get(&gid).and_then(|l| l.first()).map_or(0, |&g| data_addr_in(img, overlay, g));
        let mut v = vec![(combat + 0x18, item_at(combat)), (combat + 0x230, first(&overlay.prefs))];
        if mov != 0 {
            v.push((mov + 0x170, first(&overlay.move_prefs)));
        }
        v
    }
}

impl Statics for OwnStatics {
    fn def(&self, gid: u32) -> Option<(Ptr, Vec<u8>)> {
        let a = own_addr(gid);
        self.defs.get(&a).map(|h| (a, h.clone()))
    }

    fn head_at(&self, a: Ptr) -> Option<Vec<u8>> {
        self.defs.get(&(a & ADDR_MASK)).cloned()
    }

    fn delta(&self) -> u64 {
        0
    }

    fn slots(&self, img: &Image, overlay: &Overlay, gid: u32, combat: Ptr, mov: Ptr) -> Vec<(Ptr, u64)> {
        self.char_slots(img, overlay, gid, combat, mov)
    }

    fn ability(&self, gid: u32, level: i32) -> Option<(Ptr, Ptr)> {
        Some((own_addr(gid), self.row(gid, level)?))
    }
}
