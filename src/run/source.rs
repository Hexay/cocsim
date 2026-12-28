//! Keeps track of where each run gets its static data and new object addresses.
use super::alloc::BirthAlloc;
use super::groups::{no_array, set_array};
use crate::image::Image;

/// `Groups::lend_arrays` of a run at its own addresses: a combat without a +0x380 array gets a buffer of its own.
pub(super) fn lend_buffers(img: &mut Image, al: &dyn BirthAlloc) {
    for c in no_array(img) {
        set_array(img, c, al.word(c + 0x380).unwrap_or(0));
    }
}
