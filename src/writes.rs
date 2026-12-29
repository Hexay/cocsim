//! Buffers bytes written but not yet applied to the image, so that a stage can be rolled back or committed.
use super::mem::ADDR_MASK;
use super::page_table::{PageTable, Pages, page};

const LINE: u64 = 64;

#[derive(Clone, Copy)]
struct Line {
    key: u64,
    /// bit i: byte i is stored
    mask: u64,
    bytes: [u8; LINE as usize],
    /// the recording this line was last saved in
    saved_in: u32,
}

/// The line of an address, whatever its higher bits.
pub fn line_of(a: u64) -> u64 {
    (a & ADDR_MASK) / LINE
}

/// What a range of addresses holds.
#[derive(Debug, PartialEq, Eq)]
pub enum Cover {
    Nothing,
    /// every byte, as a little-endian word
    All(u64),
    Part,
}

/// A recording's start, for `rollback`, `commit` and `touched`.
#[must_use]
pub struct Mark {
    at: usize,
    lines: usize,
    outer: u32,
}

#[derive(Default, Clone)]
pub struct Writes {
    table: PageTable,
    lines: Vec<Line>,
    /// (position, line before the recording touched it)
    saved: Vec<(u32, Line)>,
    /// the open recording (0: none) and the last one opened
    open: u32,
    last: u32,
    pages: Option<Box<Pages>>,
    /// the lines stored to since the last `take_touches`, when asked for
    touches: Option<Vec<u64>>,
}

fn bits(off: u64, n: usize) -> u64 {
    (u64::MAX >> (64 - n)) << off
}

impl Writes {
    #[inline]
    fn line(&self, a: u64) -> Option<&Line> {
        self.table.get(a / LINE).map(|i| &self.lines[i as usize])
    }

    /// The line of `a`, made when missing, saved for the open recording.
    fn line_mut(&mut self, a: u64) -> &mut Line {
        let key = a / LINE;
        let i = self.table.get(key).unwrap_or_else(|| {
            let i = self.lines.len() as u32;
            self.table.set(key, Some(i));
            self.pages.get_or_insert_with(Pages::none).add(a);
            self.lines.push(Line { key, mask: 0, bytes: [0; LINE as usize], saved_in: 0 });
            i
        });
        let l = &mut self.lines[i as usize];
        if l.saved_in != self.open || self.open == 0 {
            if let Some(t) = &mut self.touches {
                t.push(line_of(a));
            }
        }
        if l.saved_in != self.open {
            if self.open != 0 {
                self.saved.push((i, *l));
            }
            l.saved_in = self.open;
        }
        l
    }

    /// False: nothing is stored in the page of `a`, nor under a higher bit of it.
    #[inline]
    pub fn near(&self, a: u64) -> bool {
        let (w, bit) = page(a);
        self.pages.as_ref().is_some_and(|p| p.any[w] & bit != 0)
    }

    /// False: nothing is stored in the page of `a` under a higher bit of it.
    #[inline]
    pub fn near_high(&self, a: u64) -> bool {
        let (w, bit) = page(a);
        self.pages.as_ref().is_some_and(|p| p.high[w] & bit != 0)
    }

    /// `n` (1 to 8) bytes at `a`, a multiple of `n`; None: some are stored and some not, or an address with a higher bit
    /// may hold them.
    #[inline(always)]
    pub fn aligned(&self, a: u64, n: usize) -> Option<Cover> {
        if !self.near(a) {
            return Some(Cover::Nothing);
        }
        if self.near_high(a) {
            return None;
        }
        let Some(l) = self.line(a) else { return Some(Cover::Nothing) };
        let o = a % LINE;
        let want = bits(o, n);
        match l.mask & want {
            0 => Some(Cover::Nothing),
            m if m == want => Some(Cover::All(u64::from_le_bytes(*l.bytes[(o & !7) as usize..].first_chunk()?) >> (8 * (o & 7)) & u64::MAX >> (64 - 8 * n))),
            _ => None,
        }
    }

    /// Drops the lines made since there were `n`, empty again.
    fn forget_lines(&mut self, n: usize) {
        if self.lines.len() == n {
            return;
        }
        self.lines.drain(n..).for_each(|l| self.table.remove(l.key));
        let mut pages = Pages::none();
        self.lines.iter().for_each(|l| pages.add(l.key * LINE));
        self.pages = Some(pages);
    }

    #[inline]
    pub fn get(&self, a: u64) -> Option<u8> {
        let (l, o) = (self.line(a)?, a % LINE);
        (l.mask >> o & 1 != 0).then(|| l.bytes[o as usize])
    }

    pub fn contains(&self, a: u64) -> bool {
        self.get(a).is_some()
    }

    /// The lines (`line_of`) stored to since the last call; None on the first one.
    pub fn take_touches(&mut self) -> Option<Vec<u64>> {
        self.touches.replace(Vec::new())
    }

    /// Whether a line of the `n` bytes from `a` holds anything.
    pub fn any_in(&self, a: u64, n: u64) -> bool {
        !self.lines.is_empty() && (a / LINE..=(a + n - 1) / LINE).any(|k| self.line(k * LINE).is_some_and(|l| l.mask != 0))
    }

    /// `n` (1 to 8) bytes at `a`.
    #[inline]
    pub fn cover(&self, a: u64, n: usize) -> Cover {
        let o = a % LINE;
        if o + n as u64 > LINE {
            return self.cover_across(a, n);
        }
        let Some(l) = self.line(a) else { return Cover::Nothing };
        let want = bits(o, n);
        match l.mask & want {
            0 => Cover::Nothing,
            m if m == want => Cover::All(word(&l.bytes[o as usize..o as usize + n])),
            _ => Cover::Part,
        }
    }

    fn cover_across(&self, a: u64, n: usize) -> Cover {
        let got: Vec<u8> = (a..a + n as u64).filter_map(|x| self.get(x)).collect();
        match got.len() {
            0 => Cover::Nothing,
            k if k == n => Cover::All(word(&got)),
            _ => Cover::Part,
        }
    }

    pub fn insert(&mut self, a: u64, b: u8) {
        let (l, o) = (self.line_mut(a), a % LINE);
        l.bytes[o as usize] = b;
        l.mask |= 1 << o;
    }

    /// The low `n` bytes of `v` at `a`.
    pub fn store(&mut self, a: u64, n: usize, v: u64) {
        let o = a % LINE;
        if o + n as u64 > LINE {
            return (0..n).for_each(|i| self.insert(a + i as u64, (v >> (8 * i)) as u8));
        }
        let l = self.line_mut(a);
        l.bytes[o as usize..o as usize + n].copy_from_slice(&v.to_le_bytes()[..n]);
        l.mask |= bits(o, n);
    }

    pub fn remove(&mut self, a: u64) {
        if self.contains(a) {
            self.line_mut(a).mask &= !(1 << (a % LINE));
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (u64, u8)> + '_ {
        self.lines.iter().flat_map(bytes_of)
    }

    pub fn begin(&mut self) -> Mark {
        let m = Mark { at: self.saved.len(), lines: self.lines.len(), outer: self.open };
        self.last += 1;
        self.open = self.last;
        m
    }

    /// Ends the recording, its stores undone.
    pub fn rollback(&mut self, m: Mark) {
        assert!(m.at <= self.saved.len(), "the map was replaced inside a recording");
        for (i, l) in self.saved.drain(m.at..).rev() {
            self.lines[i as usize] = l;
        }
        self.forget_lines(m.lines);
        self.open = m.outer;
    }

    /// Ends the recording, its stores kept.
    pub fn commit(&mut self, m: Mark) {
        assert!(m.at <= self.saved.len(), "the map was replaced inside a recording");
        self.open = m.outer;
        if m.outer == 0 {
            self.saved.truncate(m.at);
        }
    }

    /// Ends the recording and takes its stores out again: the bytes it stored or changed, the map as it was before.
    pub fn take_touched(&mut self, m: Mark) -> Vec<Patch> {
        let mut out: Vec<Patch> = Vec::with_capacity(self.saved.len() - m.at);
        for (i, old) in &self.saved[m.at..] {
            let l = &self.lines[*i as usize];
            // the first save of a line holds it as it was at the start
            if out.iter().any(|p| p.at == l.key * LINE) {
                continue;
            }
            let kept = same_bytes(&old.bytes, &l.bytes) & old.mask;
            out.push(Patch { at: l.key * LINE, mask: l.mask & !kept, bytes: l.bytes });
        }
        self.rollback(m);
        out.retain(|p| p.mask != 0);
        out
    }

    pub fn patches(&self) -> impl Iterator<Item = Patch> + '_ {
        self.lines.iter().filter(|l| l.mask != 0).map(|l| Patch { at: l.key * LINE, mask: l.mask, bytes: l.bytes })
    }

    pub fn lay(&mut self, p: &Patch) {
        let l = self.line_mut(p.at);
        for o in p.offsets() {
            l.bytes[o] = p.bytes[o];
        }
        l.mask |= p.mask;
    }
}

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
fn same_bytes(a: &[u8; LINE as usize], b: &[u8; LINE as usize]) -> u64 {
    let mut m = 0;
    for (i, (x, y)) in a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0).enumerate() {
        let d = u64::from_le_bytes(*x) ^ u64::from_le_bytes(*y);
        let one = if d == 0 { 0xff } else { (0..8).filter(|k| d >> (8 * k) & 0xff == 0).fold(0, |m, k| m | 1u64 << k) };
        m |= one << (8 * i);
    }
    m
}

fn word(b: &[u8]) -> u64 {
    let mut w = [0; 8];
    w[..b.len()].copy_from_slice(b);
    u64::from_le_bytes(w)
}

fn bytes_of(l: &Line) -> impl Iterator<Item = (u64, u8)> + use<> {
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

#[cfg(test)]
#[path = "writes_tests.rs"]
mod tests;
