//! The game's objects as structs: named fields at the byte positions they have in the game's memory.
use super::mem::{ADDR_MASK, Ptr};

/// An object read as a whole.
pub trait View<'a>: Sized {
    const SIZE: u64;
    fn of(bytes: &'a [u8]) -> Option<Self>;
}

macro_rules! layout {
    ($($(#[$doc:meta])* $name:ident [$size:literal] { $($field:ident: $ty:ident @ $at:literal,)* })*) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy)]
        pub struct $name<'a>(&'a [u8; $size]);

        impl<'a> View<'a> for $name<'a> {
            const SIZE: u64 = $size;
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
        invisible: i32 @ 0x110,
        stun: i32 @ 0x118,
        timer: i32 @ 0x120,
    }
    Building [0x1a4] {
        wall_timer: i32 @ 0x160,
        hidden: u8 @ 0x167,
    }
    Hitpoint [0x24] {
        hp: i32 @ 0x20,
    }
}

const HITPOINT: u8 = 4;

impl Object<'_> {
    /// The hitpoint component, 0 without one; None: a pointer that needs the full read.
    #[inline(always)]
    pub fn hitpoint(&self) -> Option<Ptr> {
        let p = self.hitpoint_ptr();
        (p >> 48 & 0xff != 0xff).then_some(if self.parts() & HITPOINT == 0 { 0 } else { p & ADDR_MASK })
    }
}
