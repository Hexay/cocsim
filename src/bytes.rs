//! An object's bytes, shared between copies until one of them writes: the count and the bytes are one allocation.
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

#[derive(Clone, PartialEq, Debug)]
pub struct Bytes(Arc<[u8]>);

impl Bytes {
    /// Whether both are one unwritten copy.
    #[inline]
    pub fn same(&self, other: &Bytes) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub fn resize(&mut self, len: usize, fill: u8) {
        if len != self.len() {
            let mut v = self.to_vec();
            v.resize(len, fill);
            self.0 = v.into();
        }
    }
}

impl From<Vec<u8>> for Bytes {
    fn from(v: Vec<u8>) -> Self {
        Bytes(v.into())
    }
}

impl Deref for Bytes {
    type Target = [u8];
    #[inline(always)]
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl DerefMut for Bytes {
    #[inline]
    fn deref_mut(&mut self) -> &mut [u8] {
        Arc::make_mut(&mut self.0)
    }
}
