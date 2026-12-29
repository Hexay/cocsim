//! The stores of one line as a mask and bytes, and the loops over them.
use super::{LINE, Line, Writes};

/// The stored bytes of one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patch {
    pub at: u64,
    /// bit i: byte i is stored
    pub mask: u64,
    pub bytes: [u8; LINE as usize],
}

impl Patch {
    /// The offsets stored, in order.
    pub fn offsets(&self) -> impl Iterator<Item = usize> + Clone + use<> {
        let mut left = self.mask;
        std::iter::from_fn(move || {
            let o = (left != 0).then(|| left.trailing_zeros() as usize)?;
            left &= left - 1;
            Some(o)
        })
    }
}

/// Bit i: byte i of both is the same.
pub(super) fn same_bytes(a: &[u8; LINE as usize], b: &[u8; LINE as usize]) -> u64 {
    let mut m = 0;
    for (i, (x, y)) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0).enumerate() {
        let d = u64::from_le_bytes(*x) ^ u64::from_le_bytes(*y);
        let one = if d == 0 { 0xff } else { (0..8).filter(|k| d >> (8 * k) & 0xff == 0).fold(0, |m, k| m | 1u64 << k) };
        m |= one << (8 * i);
    }
    m
}

pub(super) fn word(b: &[u8]) -> u64 {
    let mut w = [0; 8];
    w[..b.len()].copy_from_slice(b);
    u64::from_le_bytes(w)
}

pub(super) fn bytes_of(l: &Line) -> impl Iterator<Item = (u64, u8)> + use<> {
    let l = *l;
    (0..LINE).filter(move |o| l.mask >> o & 1 != 0).map(move |o| (l.key * LINE + o, l.bytes[o as usize]))
}

impl Extend<(u64, u8)> for Writes {
    fn extend<I: IntoIterator<Item = (u64, u8)>>(&mut self, it: I) {
        it.into_iter().for_each(|(a, b)| self.insert(a, b));
    }
}

impl FromIterator<(u64, u8)> for Writes {
    fn from_iter<I: IntoIterator<Item = (u64, u8)>>(it: I) -> Self {
        let mut w = Writes::default();
        w.extend(it);
        w
    }
}

impl IntoIterator for Writes {
    type Item = (u64, u8);
    type IntoIter = std::vec::IntoIter<(u64, u8)>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter().collect::<Vec<_>>().into_iter()
    }
}
