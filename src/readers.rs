//! How a read is answered: directly from a recorded object when no store is near, else from the stores, the context's
//! weapon data or the underlying sources.
use super::columns::Columns;
use super::mem::{Ptr, R};
use super::memory::{DATA_DMG_TARGET, Memory};
use super::preferences::DATA_BASE;
use super::writes::Cover;
use std::cell::Cell;

/// The objects read last, by page: (start, bytes, pool).
pub type Near<'a> = [Cell<Held<'a>>; NEAR];
pub type Held<'a> = (u64, &'a [u8], u8);
/// in place of a pool: the head of a data object
const HEAD: u8 = 255;
pub const NEAR: usize = 32;

/// bytes of an AttackerItemData served from the overlay
const ITEM: u64 = 0x300;

/// The context's own weapon data: the length of its recorded head, its columns and level.
#[derive(Clone, Copy)]
pub struct OwnItem<'a> {
    head: u64,
    row: &'a Columns<Vec<i64>>,
    level: usize,
}

impl<'a> Memory<'a> {
    /// `read` of an aligned word that is wholly stored, or of an object and not stored: what most reads are.
    #[inline(always)]
    pub fn quick(&self, a: Ptr, n: usize) -> Option<u64> {
        if a % n as u64 != 0 {
            return None;
        }
        let v = match self.writes.aligned(a, n)? {
            Cover::All(v) => v,
            _ => self.held(a, n)?,
        };
        (n != 8 || v >> 48 & 0xff != 0xff).then_some(v)
    }

    /// Reads the recorded object's word, ignoring anything stored there since.
    #[inline(always)]
    fn held(&self, a: Ptr, n: usize) -> Option<u64> {
        let (mut base, mut by, _) = self.near[(a >> 12) as usize % NEAR].get();
        if a.wrapping_sub(base) >= by.len() as u64 {
            if let Some(((at, ..), Some(own))) = self.own.get() {
                if n < 8 && (own.head..ITEM).contains(&a.wrapping_sub(at)) {
                    return self.own_column(a);
                }
            }
            if a >= DATA_BASE {
                if let Some(v) = self.kept(a, n) {
                    return Some(v);
                }
            }
            (base, by, _) = self.fetch(a)?;
        }
        let s = by.get((a - base) as usize..)?;
        Some(match n {
            4 => u32::from_le_bytes(*s.first_chunk()?) as u64,
            8 => u64::from_le_bytes(*s.first_chunk()?),
            1 => *s.first()? as u64,
            _ => return None,
        })
    }

    /// The object's bytes from `a` on, `n` of them in one page at least, when none has been stored over.
    #[inline(always)]
    pub fn clean(&self, a: Ptr, n: u64) -> Option<&'a [u8]> {
        self.clean_in(a, n, u64::MAX)
    }

    /// `clean` when only the 64-byte `lines` from `a`, a multiple of 64, matter.
    #[inline(always)]
    pub fn clean_in(&self, a: Ptr, n: u64, lines: u64) -> Option<&'a [u8]> {
        let lines = if a % 64 == 0 { lines << (a >> 6 & 63) } else { u64::MAX };
        if (a ^ (a + n - 1)) >> 12 != 0 || !self.writes.lines_clear(a, lines) {
            return None;
        }
        let (mut base, mut by, _) = self.near[(a >> 12) as usize % NEAR].get();
        if a.wrapping_sub(base) >= by.len() as u64 {
            (base, by, _) = self.fetch(a)?;
        }
        by.get((a - base) as usize..).filter(|b| b.len() as u64 >= n)
    }

    /// The pool of the object starting at `obj`.
    #[inline(always)]
    pub(super) fn pool_at(&self, obj: Ptr) -> Option<u8> {
        let (mut base, _, mut pool) = self.near[(obj >> 12) as usize % NEAR].get();
        if base != obj {
            (base, _, pool) = self.fetch(obj)?;
        }
        (base == obj && pool != HEAD).then_some(pool)
    }

    /// Puts the object or data head holding `a` at hand.
    #[inline(never)]
    fn fetch(&self, a: Ptr) -> Option<Held<'a>> {
        // no object holds a word of the context's own item (`own_item`), nor its head one past its end
        if let Some(((at, ..), Some(own))) = self.own.get() {
            if (own.head..ITEM).contains(&a.wrapping_sub(at)) {
                return None;
            }
        }
        let at = self.img.objs.holding(a).map(|(b, o)| (b, &o.bytes[..], o.pool))
            .or_else(|| self.img.defs.holding(a).map(|(b, h)| (b, h, HEAD)))?;
        self.near[(a >> 12) as usize % NEAR].set(at);
        Some(at)
    }

    fn own_item(&self) -> Option<OwnItem<'a>> {
        let (at, gid, level) = self.data_gid()?;
        let head = self.img.defs.holding(at).map_or(0, |(b, h)| b + h.len() as u64 - at);
        // An item the game allocated may be recorded as an object, which the general lookup finds.
        let free = [at, at + ITEM / 2, at + ITEM - 1].iter().all(|&a| self.img.objs.holding(a).is_none());
        let row = self.overlay.data.get(&gid).filter(|_| free)?;
        Some(OwnItem { head, row, level })
    }

    /// What `raw` answers past the head of the context's own item.
    #[inline]
    fn own_column(&self, addr: Ptr) -> Option<u64> {
        let (at, gid, level) = self.data?;
        let off = addr.wrapping_sub(at);
        if off >= ITEM {
            return None;
        }
        let own = match self.own.get() {
            Some((of, own)) if of == (at, gid, level) => own,
            _ => {
                let own = self.own_item();
                self.own.set(Some(((at, gid, level), own)));
                own
            }
        }?;
        if off == 0 || off < own.head || off == DATA_DMG_TARGET {
            return None;
        }
        let lv = own.row.get(&off)?;
        lv.get(own.level).or(lv.last()).map(|v| *v as u64)
    }

    /// A word that has been partly overwritten.
    fn by_byte(&self, addr: Ptr, n: usize, what: &str) -> R<u64> {
        let mut v = 0u64;
        for i in (0..n as u64).rev() {
            let b = match self.writes.get(addr + i) {
                Some(b) => b as u64,
                None => self.raw(addr + i, 1, what)?,
            };
            v = v << 8 | b;
        }
        Ok(v)
    }

    /// `read` where `quick` does not answer.
    #[inline(never)]
    pub fn read_on(&mut self, addr: Ptr, n: usize, what: &str) -> R<u64> {
        let v = match self.writes.cover(addr, n) {
            Cover::Nothing => match self.own_column(addr).or_else(|| self.held(addr, n)) {
                Some(v) => v,
                None => self.raw(addr, n, what)?,
            },
            Cover::All(v) => v,
            Cover::Part => self.by_byte(addr, n, what)?,
        };
        Ok(if n == 8 { self.unheld_data(v).unwrap_or(v) } else { v })
    }
}
