//! `Objs` as a collection: indexing, iteration, extension.
use super::{Obj, Objs};
use std::iter::Zip;
use std::ops::Index;

impl Index<&u64> for Objs {
    type Output = Obj;
    fn index(&self, k: &u64) -> &Obj {
        self.get(k).expect("an object at this address")
    }
}

pub type Iter<'a> = Zip<std::slice::Iter<'a, u64>, std::slice::Iter<'a, Obj>>;

impl<'a> IntoIterator for &'a Objs {
    type Item = (&'a u64, &'a Obj);
    type IntoIter = Iter<'a>;
    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl Extend<(u64, Obj)> for Objs {
    fn extend<I: IntoIterator<Item = (u64, Obj)>>(&mut self, it: I) {
        for (k, o) in it {
            self.insert(k, o);
        }
    }
}

impl IntoIterator for Objs {
    type Item = (u64, Obj);
    type IntoIter = std::vec::IntoIter<(u64, Obj)>;
    fn into_iter(self) -> Self::IntoIter {
        self.order.keys.iter().copied().zip(self.vals).collect::<Vec<_>>().into_iter()
    }
}
