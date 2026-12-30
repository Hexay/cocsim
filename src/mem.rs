//! Game memory as the simulation logic sees it: little-endian words at the game's addresses, read through one trait so
//! the same logic can run on different sources. A read the source cannot answer is a `Missing` input, never a default.

use super::layout::{Placed, View};

pub type Ptr = u64;
pub const ADDR_MASK: u64 = (1 << 56) - 1;

/// An input the logic needed and the source lacks, by name. One pointer wide, so that a read returns in registers.
#[allow(clippy::box_collection)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing(pub Box<String>);

pub type R<T> = Result<T, Missing>;

#[cold]
pub fn missing<T>(what: impl Into<String>) -> R<T> {
    Err(Missing(Box::new(what.into())))
}

pub trait Mem {
    /// The object at `a` as a struct; None: read it word by word (the source has no whole objects, or a store is near).
    #[inline(always)]
    fn view<'s, V: View<'s>>(&'s self, _a: Ptr) -> Option<V> {
        None
    }

    /// Position and size of a character or building; None: as for `view`.
    #[inline(always)]
    fn placed(&self, _obj: Ptr) -> Option<Placed> {
        None
    }

    /// `n` (1, 2, 4 or 8) little-endian bytes at `addr`, tag byte stripped; `what` names the field.
    fn read(&mut self, addr: Ptr, n: usize, what: &str) -> R<u64>;

    /// GameObject vt+0xa0 getType: 0 building, 1 character, 2 projectile, 4 trap, 7 spell.
    fn get_type(&mut self, obj: Ptr) -> R<i32>;

    fn global_u8(&mut self, off: u64) -> R<u8>;

    fn global_i32(&mut self, off: u64) -> R<i32>;

    /// A word of a static data object the source keeps outside memory. `off` may lie past the recorded head or be a
    /// `DEF_*` pseudo-offset that follows a pointer.
    fn def_word(&mut self, def: Ptr, off: u64, what: &str) -> R<i64>;

    /// Element `level` of a static data object's per-level array at `off` (the loader's `[def + off][level]`).
    fn level_word(&mut self, def: Ptr, off: u64, level: i32, what: &str) -> R<i64>;

    /// Later reads see the stored bytes.
    fn write(&mut self, addr: Ptr, n: usize, v: u64, what: &str) -> R<()>;

    /// Drops the pathfinder's cached paths. Sources without a cache do nothing.
    fn forget_paths(&mut self) {}

    /// The wall's tile takes its current price. Sources without a tile map do nothing.
    fn reprice_wall(&mut self, _wall: Ptr) -> R<()> {
        Ok(())
    }

    /// A client pointer list {data +`data_off`, count +`count_off`} of the object at `base`.
    fn ptr_list(&mut self, base: Ptr, data_off: u64, count_off: u64, what: &str) -> R<Vec<Ptr>>;

    /// The component pointer at `off` of the game object `obj`; 0 when it is null or its bit in the byte at `bits` is not
    /// set.
    fn component(&mut self, obj: Ptr, off: u64, bits: u64, mask: u8, what: &str) -> R<Ptr> {
        let p = self.ptr(obj, off, what)?;
        Ok(if p == 0 || self.u8(obj, bits, "obj component bits")? & mask == 0 { 0 } else { p })
    }

    /// Whether an ability of component `comp` is active and has property `prop`.
    fn active_property(&mut self, comp: Ptr, prop: i32) -> R<bool> {
        for a in self.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")? {
            if self.ability_has(a, prop)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether ability `a` is active and has property `prop`.
    fn ability_has(&mut self, a: Ptr, prop: i32) -> R<bool> {
        if self.u8(a, 0xca, "ability+0xca active")? == 0 {
            return Ok(false);
        }
        let data = self.ptr(a, 0x18, "ability+0x18 data")?;
        let word = self.read(data + 0xe0 + 8 * (prop >> 6) as u64, 8, "ability data+0xe0 properties")?;
        Ok(word >> (prop & 0x3f) & 1 != 0)
    }

    fn u8(&mut self, base: Ptr, off: u64, what: &str) -> R<u8> {
        Ok(self.read(base + off, 1, what)? as u8)
    }

    fn i32(&mut self, base: Ptr, off: u64, what: &str) -> R<i32> {
        Ok(self.read(base + off, 4, what)? as u32 as i32)
    }

    fn ptr(&mut self, base: Ptr, off: u64, what: &str) -> R<Ptr> {
        Ok(self.read(base + off, 8, what)? & ADDR_MASK)
    }

    fn set_i32(&mut self, base: Ptr, off: u64, v: i32, what: &str) -> R<()> {
        self.write(base + off, 4, v as u32 as u64, what)
    }
}

/// Pseudo-offset that reads the wall flag of a building's class.
pub const DEF_CLASS_71: u64 = 0x370_0071;
