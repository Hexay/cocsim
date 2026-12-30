//! The words of the static tables: building sizes, per-level columns, and what lies past a recorded data head.
use super::columns::Columns;
use super::layout::Size;
use super::mem::{ADDR_MASK, DEF_CLASS_71, Ptr, R, missing};
use super::data_names::Names;
use super::memory::{Memory, ROWS, word};
use super::preferences::DATA_BASE;
use std::cell::{Cell, RefCell};
use std::sync::Arc;

const KEPT: usize = 256;

/// The last answers of `static_word` at the run's own data addresses, where no object lies. They hold for as long as
/// the names they were found by say the same.
#[derive(Clone, Default)]
pub struct Statics {
    /// (address and bytes, word)
    words: RefCell<Vec<Cell<(u64, u64)>>>,
    names: RefCell<Option<Arc<Names>>>,
}

impl Statics {
    fn slot(addr: Ptr) -> usize {
        (addr >> 2 ^ addr >> 10) as usize % KEPT
    }

    #[inline]
    fn get(&self, addr: Ptr, n: usize) -> Option<u64> {
        let (key, v) = self.words.borrow().get(Self::slot(addr))?.get();
        (key == addr << 4 | n as u64).then_some(v)
    }

    fn set(&self, addr: Ptr, n: usize, v: u64) {
        if let Some(c) = self.words.borrow().get(Self::slot(addr)) {
            c.set((addr << 4 | n as u64, v));
        }
    }
}

impl<'a> Memory<'a> {
    /// The size of the building type at `data`.
    #[inline]
    pub(super) fn size(&self, data: Ptr) -> Option<Size> {
        let units = self.units.get_or_init(|| self.img.units());
        units.sizes.get_or_init(|| self.img.objs.of_pool(3).filter_map(|(_, o)| {
            let data = u64::from_le_bytes(*o.bytes.get(0x18..)?.first_chunk()?) & ADDR_MASK;
            let of = |off: u64| self.row(data)?.get(&off).map(|v| *v as i32);
            Some((data, Size::new(of(0xb4)?, of(0xb8)?, of(0xbc)?, of(DEF_CLASS_71)? != 0)))
        }).collect()).get(&data).copied()
    }

    /// The per-level columns of the data at `def`.
    pub(super) fn level_row(&self, def: Ptr) -> Option<&'a Columns<Vec<i64>>> {
        let slot = &self.levels[(def >> 6 ^ def >> 12) as usize % ROWS];
        let (at, row) = slot.get();
        if at == def && row.is_some() {
            return row;
        }
        let row = self.img.defs.gid_at(def).and_then(|gid| self.overlay.data.get(&gid));
        slot.set((def, row));
        row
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
        if let Some(v) = self.static_word(addr, n, what) {
            if let (Ok(v), true) = (&v, self.may_keep(addr)) {
                self.statics().set(addr, n, *v);
            }
            return v;
        }
        if let Some(v) = super::strict_read::shell(self.img, addr, n, what) {
            return Ok(v);
        }
        super::strict_read::note(self.img, addr, what);
        missing(format!("{what} (not recorded)"))
    }

    /// Whether the word at `addr` is the same in every context.
    #[inline]
    fn may_keep(&self, addr: Ptr) -> bool {
        addr >= DATA_BASE && self.data.is_none_or(|d| addr.wrapping_sub(d.0) >= 0x300)
    }

    /// A kept answer of `static_word`.
    pub(super) fn kept(&self, addr: Ptr, n: usize) -> Option<u64> {
        if self.may_keep(addr) { self.statics().get(addr, n) } else { None }
    }

    /// What the image keeps, emptied when the names changed.
    fn statics(&self) -> &'a Statics {
        let kept = self.img.statics();
        let now = self.names();
        if kept.names.borrow().as_ref().is_some_and(|n| Arc::ptr_eq(n, now)) {
            return kept;
        }
        let (datas, prefs) = (self.datas(), self.prefs());
        let same = kept.names.borrow().as_ref().is_some_and(|n| {
            n.defs.same(&now.defs) && n.datas.get() == Some(datas) && n.prefs.get() == Some(prefs)
        });
        if !same {
            *kept.words.borrow_mut() = vec![Cell::new((0, 0)); KEPT];
        }
        *kept.names.borrow_mut() = Some(now.clone());
        kept
    }

    /// A word that needs no context.
    fn static_word(&self, addr: Ptr, n: usize, what: &str) -> Option<R<u64>> {
        // another combat's AttackerItemData, by its owner's GlobalID and level
        let datas = self.datas();
        if let Some((base, (gid, level))) = datas.range(..=addr).next_back() {
            if addr == *base && n == 8 {
                if let Some(def) = self.def_by_gid(*gid) {
                    return Some(Ok(def));
                }
            }
            if addr - base < 0x300 {
                if let Some(v) = self.item_column(*gid, addr - base, *level, what) {
                    return Some(v);
                }
            }
        }
        if let Some(v) = self.pref_word(addr, what) {
            return Some(v);
        }
        // static data past its F head: the head's GlobalID, level 0 (level-invariant columns only)
        let (base, gid) = self.img.defs.before(addr).filter(|(base, _)| addr - base < 0x300)?;
        self.column(gid, addr - base, 0, what)
    }
}
