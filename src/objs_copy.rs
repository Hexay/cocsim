//! Copies of an image made from a retired one: an object both still share costs a pointer comparison, where a fresh
//! copy counts one more owner of every object and dropping the retired one counts them down again.
use super::Objs;
use crate::image::Image;
use std::sync::Arc;

impl Objs {
    /// `src.clone()` out of what `self` holds.
    fn renewed(self, src: &Objs) -> Objs {
        let (mut vals, mut written) = (self.vals, self.written);
        let (had, keys) = (&self.order.keys, &src.order.keys);
        // the lists agree up to the first object that came or left, and again after the last
        let head = if Arc::ptr_eq(&self.order, &src.order) { had.len() } else { had.iter().zip(keys).take_while(|(a, b)| a == b).count() };
        let room = had.len().min(keys.len()) - head;
        let tail = had.iter().rev().zip(keys.iter().rev()).take(room).take_while(|(a, b)| a == b).count();
        vals.splice(head..had.len() - tail, src.vals[head..keys.len() - tail].iter().cloned());
        for (v, o) in vals.iter_mut().zip(&src.vals) {
            if v.pool != o.pool || !v.bytes.same(&o.bytes) {
                *v = o.clone();
            }
        }
        written.clone_from(&src.written);
        Objs { order: src.order.clone(), vals, written, ..*src }
    }
}

/// Retired images, to make the next copies from.
#[derive(Default, Clone)]
pub struct Spares(Vec<Image>);

impl Spares {
    /// As many as a sub-step copies.
    const ROOM: usize = 2;

    pub fn copy(&mut self, of: &Image) -> Image {
        let Some(old) = self.0.pop() else { return of.clone() };
        Image {
            objs: old.objs.renewed(&of.objs),
            synth: old.synth.renewed(&of.synth),
            defs: of.defs.clone(),
            wall_costs: of.wall_costs.clone(),
            wall_watch: of.wall_watch.clone(),
            paths: of.paths.clone(),
            repriced: of.repriced.clone(),
            views: of.views.clone(),
        }
    }

    pub fn retire(&mut self, img: Image) {
        if self.0.len() < Self::ROOM {
            self.0.push(img);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Obj;

    fn set(it: &[(u64, u8, u8)]) -> Objs {
        let mut s = Objs::default();
        s.extend(it.iter().map(|&(k, p, b)| (k, Obj::new(p, vec![b; 8]))));
        s
    }

    #[test]
    fn a_renewed_copy_is_a_clone() {
        let old = set(&[(0x1000, 1, 1), (0x2000, 1, 2), (0x3000, 1, 3), (0x5000, 1, 5)]);
        let mut now = old.clone();
        now.get_mut(&0x2000).unwrap().bytes[0] = 9;
        now.remove(&0x3000);
        now.insert(0x4000, Obj::new(2, vec![4; 16]));
        now.insert(0x500, Obj::new(3, vec![7; 8]));
        for from in [old, Objs::default(), set(&[(0x9000, 1, 1)])] {
            let got = from.renewed(&now);
            assert!(got.iter().map(|(k, o)| (k, o.pool, &o.bytes)).eq(now.iter().map(|(k, o)| (k, o.pool, &o.bytes))));
            assert!(got.keys().all(|k| got.shares(&now, *k)));
            assert_eq!((got.stamp(), got.moves(), got.clock(), got.joined()), (now.stamp(), now.moves(), now.clock(), now.joined()));
            assert_eq!((got.written, got.direct), (now.written.clone(), now.direct));
        }
    }
}
