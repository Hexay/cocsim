//! Where built objects are allocated and where static data is.
use crate::char_ctor::HeapWords;
use crate::image::Image;
use crate::mem::Ptr;
use crate::memory::Overlay;

pub trait Alloc {
    /// Address and byte length of object `gid` (+0x30) of `pool`; gid 0: the pool's only object (LogicLevel …).
    fn object(&self, pool: u8, gid: u32) -> Option<(Ptr, usize)>;
    /// A component or sub-object the owner holds at `owner + off`: its address and length (`pool` checked).
    fn child(&self, owner: Ptr, off: u64, pool: u8) -> Option<(Ptr, usize)>;
    /// The address of a heap buffer whose pointer is stored at `at`.
    fn heap(&self, at: Ptr) -> Option<u64>;
    fn words(&self) -> &dyn HeapWords;
    /// Slots whose answer is static data (`Statics::slots`), not the allocator's.
    fn fix(&self, slots: Vec<(Ptr, u64)>);
}

pub trait Statics {
    /// Address of the static data object with GlobalID `gid`, and its 0x40-byte head.
    fn def(&self, gid: u32) -> Option<(Ptr, Vec<u8>)>;
    /// The head of the static data at `a`.
    fn head_at(&self, a: Ptr) -> Option<Vec<u8>>;
    /// Offset from static vtable addresses to their runtime addresses.
    fn delta(&self) -> u64;
    /// The data pointers the ctors of a combat (movement `mov`, 0: none) of data `gid` copy, as (slot, word).
    fn slots(&self, img: &Image, overlay: &Overlay, gid: u32, combat: Ptr, mov: Ptr) -> Vec<(Ptr, u64)>;
    /// Head and level row of ability `gid`; None: the addresses the abilities file names.
    fn ability(&self, gid: u32, level: i32) -> Option<(Ptr, Ptr)>;
}

/// Object record size in bytes for each pool.
pub fn pool_len(pool: u8) -> usize {
    match pool {
        0 => 0x240,
        1 => 0x2c8,
        2 => 0x1f0,
        3 => 0x248,
        5 => 0x158,
        6..=8 | 27 | 30 | 35 => 0x200,
        12 | 17 => 0x4d0,
        13 | 18 => 0x138,
        14 => 0x1b0,
        19 | 24 => 0xf8,
        28 => 0x5c0,
        29 => 0x300,
        31 => 0x1f0,
        32 => 0x40,
        33 => 0xa0,
        36 => 0xd0,
        37 => 0x50,
        38 => 0x150,
        39 => 0x80,
        40 => 0x108,
        42 => 0x88,
        _ => 0x180,
    }
}
