//! The memory a mechanic works on: the battle image, its own writes on top, and the game's tables.
use super::columns::Columns;
use super::image::{Image, Obj};
use super::data_names::Names;
use super::mem::{ADDR_MASK, Mem, Ptr, R, missing};
use super::readers::{NEAR, Near, OwnItem};
pub use super::overlay_csv::Overlay;
use super::unit_lists::UnitLists;
use super::writes::Writes;
use std::sync::Arc;
use std::cell::{Cell, OnceCell};
use std::collections::{BTreeMap, HashMap};

/// The data object a case may read past its head: (data address, owner GlobalID, level index).
pub type DataCtx = Option<(Ptr, u32, usize)>;

/// `n` (1 to 8) little-endian bytes of one object.
#[inline]
pub(crate) fn word(img: &Image, a: u64, n: usize) -> Option<u64> {
    let (b, _, by) = img.holding(a)?;
    let s = by.get((a - b) as usize..)?;
    match n {
        8 => s.first_chunk().map(|w| u64::from_le_bytes(*w)),
        4 => s.first_chunk().map(|w| u32::from_le_bytes(*w) as u64),
        _ => s.get(..n).map(|w| w.iter().rev().fold(0, |v, x| v << 8 | *x as u64)),
    }
}

/// (data pointer, owner GlobalID, level index) for overlay reads of the combat's AttackerItemData.
pub fn data_ctx(img: &Image, combat: Ptr) -> DataCtx {
    let ptr = |b: &[u8], o: usize| Some(u64::from_le_bytes(*b.get(o..)?.first_chunk()?) & ADDR_MASK);
    let (at, _, c) = img.holding(combat)?;
    let at = (combat - at) as usize;
    let (data, owner) = (ptr(c, at + 0x18)?, ptr(c, at + 8)?);
    let o = img.objs.get(&owner)?;
    let gid = img.defs.gid_at(ptr(&o.bytes, 0x18)?)?;
    let level = o.bytes.get(if o.pool == 0 { 0x140 } else { 0x158 }..)?.first_chunk()?;
    Some((data, gid, u32::from_le_bytes(*level) as usize))
}

/// Maps each recorded weapon's data pointer to its owner's or weapon mode's GlobalID and level index.
fn combat_data(img: &Image, weapons: &HashMap<u32, u32>) -> BTreeMap<Ptr, (u32, usize)> {
    let mut out = BTreeMap::new();
    for (a, o) in img.objs.of_pools(&[0, 3]) {
        if o.bytes.len() < 0x48 || o.bytes[0x34] & 2 == 0 {
            continue;
        }
        let combat = u64::from_le_bytes(o.bytes[0x40..0x48].try_into().unwrap()) & ADDR_MASK;
        if let Some((data, gid, level)) = data_ctx(img, combat).filter(|_| combat != 0 && word(img, combat + 8, 8).map(|w| w & ADDR_MASK) == Some(*a)) {
            let own = u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap());
            out.insert(data, (weapons.get(&own).copied().unwrap_or(gid), level));
        }
    }
    out
}

const ROWS: usize = 16;

/// `Mem` over the recorded image, the CSV overlay and the simulation's own writes.
pub struct Memory<'a> {
    pub img: &'a Image,
    pub overlay: &'a Overlay,
    pub data: DataCtx,
    pub writes: Writes,
    /// the objects read last, by page: (start, bytes)
    pub(super) near: Near<'a>,
    names: OnceCell<Arc<Names>>,
    units: OnceCell<Arc<UnitLists>>,
    /// the static rows read last, by data address
    rows: [Cell<(Ptr, Option<&'a Columns<i64>>)>; ROWS],
    /// `own_item` (readers.rs) of the context it was looked up for
    pub(super) own: Cell<Option<((Ptr, u32, usize), Option<OwnItem<'a>>)>>,
}

impl<'a> Memory<'a> {
    /// False: no ability of component `comp`, whose list is `list`, has property `prop`, active or not.
    #[inline]
    pub fn may_have(&self, comp: Ptr, list: &Obj, prop: i32) -> bool {
        let units = self.units.get_or_init(|| self.img.units());
        match units.properties.get_or_init(|| self.img.properties()).get(&comp) {
            Some((of, all)) if of.same(&list.bytes) && (0..128).contains(&prop) => all >> prop & 1 != 0,
            _ => true,
        }
    }

    pub fn new(img: &'a Image, overlay: &'a Overlay, data: DataCtx) -> Self {
        Memory { img, overlay, data, writes: Writes::default(),
                 near: [const { Cell::new((0, &[])) }; NEAR], names: OnceCell::new(), units: OnceCell::new(),
                 rows: [const { Cell::new((0, None)) }; ROWS],
                 own: Cell::new(None) }
    }

    pub(super) fn prefs(&self) -> &BTreeMap<Ptr, u32> {
        self.names().prefs.get_or_init(|| super::preferences::pref_objects(self.img, self.overlay))
    }

    fn row(&self, def: Ptr) -> Option<&'a Columns<i64>> {
        let slot = &self.rows[(def >> 6 ^ def >> 12) as usize % ROWS];
        let (at, row) = slot.get();
        if at == def && row.is_some() {
            return row;
        }
        let row = self.img.defs.gid_at(def).and_then(|gid| self.overlay.bdata.get(&gid));
        slot.set((def, row));
        row
    }

    fn names(&self) -> &Names {
        self.names.get_or_init(|| self.img.names())
    }
}

/// The abilities an AbilityList record names.
pub fn ability_ptrs(o: &Obj) -> impl Iterator<Item = Ptr> + '_ {
    let n = (u32::from_le_bytes(o.bytes[0..4].try_into().unwrap()) as usize).min((o.bytes.len() - 0x10) / 8);
    o.bytes[0x10..0x10 + 8 * n].as_chunks::<8>().0.iter().map(|w| u64::from_le_bytes(*w) & ADDR_MASK)
}

impl Mem for Memory<'_> {
    #[inline(always)]
    fn read(&mut self, addr: Ptr, n: usize, what: &str) -> R<u64> {
        match self.quick(addr, n) {
            Some(v) => Ok(v),
            None => self.read_on(addr, n, what),
        }
    }

    fn write(&mut self, addr: Ptr, n: usize, v: u64, _: &str) -> R<()> {
        self.writes.store(addr, n, v);
        Ok(())
    }

    fn global_i32(&mut self, off: u64) -> R<i32> {
        let v = self.overlay.globals.get(&off).copied();
        v.map_or_else(|| missing(format!("globals+{off:#x}")), |x| Ok(x as i32))
    }

    /// Static data by the GlobalID at the def head +0x18.
    fn def_word(&mut self, def: Ptr, off: u64, what: &str) -> R<i64> {
        if let Some(v) = self.row(def).and_then(|r| r.get(&off)) {
            return Ok(*v);
        }
        let Some(gid) = self.img.defs.gid_at(def) else { return missing(format!("{what} (no def head)")) };
        missing(format!("{what} (no static column for gid {gid})"))
    }

    fn level_word(&mut self, def: Ptr, off: u64, level: i32, what: &str) -> R<i64> {
        let gid = self.img.defs.gid_at(def)
            // A served row may point to data the image does not hold.
            .or_else(|| self.pref_at(def).filter(|p| p.0 == def).map(|p| p.1));
        let Some(gid) = gid else { return missing(format!("{what} (no def head)")) };
        let v = self.column(gid, off, level.max(0) as usize, what)
            .unwrap_or_else(|| missing(format!("{what} (no overlay column for gid {gid})")))?;
        Ok(v as u32 as i32 as i64)
    }

    fn get_type(&mut self, obj: Ptr) -> R<i32> {
        match self.img.objs.get(&obj).map(|o| o.pool) {
            Some(0) => Ok(1),
            Some(1) => Ok(2),
            Some(2) => Ok(4),
            Some(3) => Ok(0),
            Some(35) => Ok(7),
            Some(super::siege_portal::PORTAL) => Ok(5),
            p => missing(format!("getType of pool {p:?}")),
        }
    }

    fn global_u8(&mut self, off: u64) -> R<u8> {
        let v = self.overlay.globals.get(&off).copied();
        v.map_or_else(|| missing(format!("globals+{off:#x}")), |x| Ok(x as u8))
    }

    /// An ability list comes from the image's own record of it.
    fn ptr_list(&mut self, base: Ptr, data_off: u64, count_off: u64, what: &str) -> R<Vec<Ptr>> {
        if (data_off, count_off) == (0x18, 0x24) {
            if let Some(o) = self.img.ability_list(base) {
                return Ok(ability_ptrs(o).collect());
            }
        }
        let n = self.i32(base, count_off, what)?;
        let data = self.ptr(base, data_off, what)?;
        (0..n.max(0) as u64).map(|i| self.ptr(data, 8 * i, what)).collect()
    }
}

pub(super) const DATA_DMG_TARGET: u64 = 0x228;

impl Memory<'_> {
    pub(super) fn datas(&self) -> &BTreeMap<Ptr, (u32, usize)> {
        self.names().datas.get_or_init(|| combat_data(self.img, &self.overlay.weapons))
    }

    /// The case's data context with its owner's weapon mode applied (the WeaponData row serves the columns).
    pub fn data_gid(&self) -> DataCtx {
        let (data, gid, level) = self.data?;
        if self.overlay.weapons.is_empty() {
            return Some((data, gid, level));
        }
        Some((data, self.datas().get(&data).map_or(gid, |e| e.0), level))
    }

    fn column(&self, gid: u32, off: u64, level: usize, what: &str) -> Option<R<u64>> {
        let lv = self.overlay.data.get(&gid)?.get(&off)?;
        Some(if lv.is_empty() { missing(format!("{what} (empty column)")) } else { Ok(lv[level.min(lv.len() - 1)] as u64) })
    }

    /// `DamageMultiplierTarget` is stored as the target's GlobalID and read back as its data address, so comparisons
    /// with data pointers work.
    pub(super) fn item_column(&self, gid: u32, off: u64, level: usize, what: &str) -> Option<R<u64>> {
        let v = self.column(gid, off, level, what)?;
        Some(if off == DATA_DMG_TARGET { v.map(|g| self.data_addr(g as u32)) } else { v })
    }

    pub(super) fn raw(&self, addr: Ptr, n: usize, what: &str) -> R<u64> {
        if let Some(v) = word(self.img, addr, n) {
            return Ok(v);
        }
        if let Some((_, gid, _)) = self.data.filter(|d| d.0 == addr && n == 8) {
            if let Some(def) = self.def_by_gid(gid) {
                return Ok(def);
            }
        }
        if let Some((data, gid, level)) = self.data_gid() {
            if addr >= data && addr < data + 0x300 {
                return self.item_column(gid, addr - data, level, what)
                    .unwrap_or_else(|| missing(format!("{what} (no overlay column for gid {gid})")));
            }
        }
        // another combat's AttackerItemData, by its owner's GlobalID and level
        let datas = self.datas();
        if let Some((base, (gid, level))) = datas.range(..=addr).next_back() {
            if addr == *base && n == 8 {
                if let Some(def) = self.def_by_gid(*gid) {
                    return Ok(def);
                }
            }
            if addr - base < 0x300 {
                if let Some(v) = self.item_column(*gid, addr - base, *level, what) {
                    return v;
                }
            }
        }
        if let Some(v) = self.pref_word(addr, what) {
            return v;
        }
        // static data past its F head: the head's GlobalID, level 0 (level-invariant columns only)
        if let Some((base, gid)) = self.img.defs.before(addr).filter(|(base, _)| addr - base < 0x300) {
            if let Some(v) = self.column(gid, addr - base, 0, what) {
                return v;
            }
        }
        if let Some(v) = super::strict_read::shell(self.img, addr, n, what) {
            return Ok(v);
        }
        super::strict_read::note(self.img, addr, what);
        missing(format!("{what} (not recorded)"))
    }

    pub fn data_pseudo(&self, data: Ptr, off: u64, what: &str) -> R<i64> {
        let ctx = self.datas().get(&data).copied();
        let Some((gid, level)) = ctx else { return missing(format!("{what} (data={data:#x} has no recorded owner)")) };
        let v = self.column(gid, off, level, what);
        v.unwrap_or_else(|| missing(format!("{what} (no overlay column for gid {gid})"))).map(|x| x as i64)
    }

    /// Element `level` of the per-level array at `off` of the static data at `data`, by its F head's GlobalID.
    pub fn data_level(&self, data: Ptr, off: u64, level: usize, what: &str) -> R<i64> {
        let Some(gid) = self.img.defs.gid_at(data) else {
            return missing(format!("{what} (data {data:#x} has no F head)"));
        };
        let v = self.column(gid, off, level, what);
        v.unwrap_or_else(|| missing(format!("{what} (no overlay column for gid {gid})"))).map(|x| x as i64)
    }

    /// Falls back to a weapon's parent data when the image does not hold the item's own head.
    fn def_by_gid(&self, gid: u32) -> Option<Ptr> {
        self.img.defs.head_of(gid)
    }

    pub fn gid(&self, obj: Ptr) -> Option<u32> {
        self.img.objs.get(&obj).filter(|o| o.pool <= 5 && o.bytes.len() >= 0x34).map(|o| {
            u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap())
        })
    }
}
