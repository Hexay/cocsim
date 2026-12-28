//! Which of a fixed list of objects were written since the last look, so that a per-sub-step scan visits those only.
//! A watch belongs to one line of images: it is copied with its image and never moved to another.
use super::mem::Ptr;
use super::objs::Objs;

#[derive(Clone, Default)]
pub struct Watch {
    /// an object and a second one its state is read from (its hitpoint component)
    pairs: Vec<(Ptr, Ptr)>,
    /// their positions, as of `Objs::moves`
    at: Vec<(Option<usize>, Option<usize>)>,
    moves: Option<u64>,
    clock: u64,
}

impl Watch {
    /// Everything counts as seen in `objs`.
    pub fn new(objs: &Objs, pairs: Vec<(Ptr, Ptr)>) -> Self {
        Watch { pairs, at: Vec::new(), moves: None, clock: objs.clock() }
    }

    /// The pairs with a written or missing object, by list position; they count as seen from now on.
    pub fn changed(&mut self, objs: &Objs) -> Vec<(usize, Ptr)> {
        if self.moves != Some(objs.moves()) {
            self.moves = Some(objs.moves());
            self.at = self.pairs.iter().map(|&(a, b)| (objs.position(a), objs.position(b))).collect();
        }
        let since = std::mem::replace(&mut self.clock, objs.clock());
        let new = |i: Option<usize>| i.is_none_or(|i| objs.written(i) > since);
        self.at.iter().enumerate().filter(|(_, (a, b))| new(*a) || new(*b)).map(|(i, _)| (i, self.pairs[i].0)).collect()
    }

    /// Pair `i` reads its second object at `b` from now on.
    pub fn rebind(&mut self, i: usize, b: Ptr) {
        if self.pairs[i].1 != b {
            self.pairs[i].1 = b;
            self.moves = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::image::{Image, Obj};
    use super::*;

    #[test]
    fn reports_written_pairs_once() {
        let mut img = Image::default();
        for a in 1..=6u64 {
            img.objs.insert(a << 12, Obj { pool: a as u8, bytes: vec![0; 16] });
        }
        let mut w = Watch::new(&img.objs, vec![(0x1000, 0x2000), (0x3000, 0x4000), (0x5000, 0x6000)]);
        assert_eq!(w.changed(&img.objs), []);
        img.poke(0x4003, 1);
        let mut copy = (img.clone(), w.clone());
        assert_eq!(w.changed(&img.objs), [(1, 0x3000)]);
        assert_eq!(w.changed(&img.objs), []);
        copy.0.objs.insert(0x800, Obj { pool: 9, bytes: vec![0; 16] });
        copy.0.poke(0x5000, 1);
        assert_eq!(copy.1.changed(&copy.0.objs), [(1, 0x3000), (2, 0x5000)]);
        img.objs.remove(&0x2000);
        assert_eq!(w.changed(&img.objs), [(0, 0x1000)]);
    }
}
