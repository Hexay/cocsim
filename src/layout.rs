//! The game's objects as structs: named fields at the byte positions they have in the game's memory.
use super::mem::{ADDR_MASK, Ptr};

/// An object read as a whole.
pub trait View<'a>: Sized {
    const SIZE: u64;
    /// the 64-byte lines its fields lie in, bit 0 the first
    const LINES: u64;
    fn of(bytes: &'a [u8]) -> Option<Self>;
}

const fn lines(at: usize, n: usize) -> u64 {
    1 << (at / 64) | 1 << ((at + n - 1) / 64)
}

macro_rules! layout {
    ($($(#[$doc:meta])* $name:ident [$size:literal] { $($field:ident: $ty:ident @ $at:literal,)* })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy)]
        pub struct $name<'a>(&'a [u8; $size]);

        impl<'a> View<'a> for $name<'a> {
            const SIZE: u64 = $size;
            const LINES: u64 = 0 $(| lines($at, size_of::<$ty>()))*;
            #[inline(always)]
            fn of(bytes: &'a [u8]) -> Option<Self> {
                bytes.first_chunk().map($name)
            }
        }

        impl $name<'_> {
            $(#[inline(always)]
            pub fn $field(&self) -> $ty {
                const N: usize = size_of::<$ty>();
                const { assert!($at + N <= $size) };
                $ty::from_le_bytes(*self.0[$at..].first_chunk::<N>().unwrap())
            })*
        }
    )*};
}

layout! {
    /// What every game object starts with.
    Object [0x128] {
        hitpoint_ptr: u64 @ 0x48,
        parts: u8 @ 0x34,
        more_parts: u8 @ 0x36,
        ability_ptr: u64 @ 0xd0,
        invisible: i32 @ 0x110,
        stun: i32 @ 0x118,
        timer: i32 @ 0x120,
    }
    Building [0x1a4] {
        wall_timer: i32 @ 0x160,
        hidden: u8 @ 0x167,
    }
    Combat [0x47c] {
        owner: u64 @ 0x8,
        active: u8 @ 0x27e,
        group_heading: u8 @ 0x2a2,
        groups: u8 @ 0x2a4,
        activation_delay: i32 @ 0x478,
    }
    Hitpoint [0x24] {
        team: i32 @ 0x14,
        hp: i32 @ 0x20,
    }
}

const HITPOINT: u8 = 4;
const ABILITIES: u8 = 8;

/// The component `p` points at, 0 when its bit is not set; None: a pointer that needs the full read.
#[inline(always)]
fn component(p: u64, set: bool) -> Option<Ptr> {
    (p >> 48 & 0xff != 0xff).then_some(if set { p & ADDR_MASK } else { 0 })
}

impl Object<'_> {
    /// The hitpoint component, 0 without one; None: a pointer that needs the full read.
    #[inline(always)]
    pub fn hitpoint(&self) -> Option<Ptr> {
        component(self.hitpoint_ptr(), self.parts() & HITPOINT != 0)
    }

    /// The ability component, as `hitpoint`.
    #[inline(always)]
    pub fn abilities(&self) -> Option<Ptr> {
        component(self.ability_ptr(), self.more_parts() & ABILITIES != 0)
    }
}
