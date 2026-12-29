//! `Objs` as a collection: indexing, iteration, extension.
use super::{Obj, Objs};
use std::iter::{Map, Zip};
use std::ops::Index;
use std::sync::Arc;

impl Index<&u64> for Objs {
    type Output = Obj;
    fn index(&self, k: &u64) -> &Obj {
        self.get(k).expect("an object at this address")
    }
}

type Held<'a> = Map<std::slice::Iter<'a, Arc<Obj>>, fn(&'a Arc<Obj>) -> &'a Obj>;
pub type Iter<'a> = Zip<std::slice::Iter<'a, u64>, Held<'a>>;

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
        let vals = self.vals.into_iter().map(Arc::unwrap_or_clone);
        self.order.keys.iter().copied().zip(vals).collect::<Vec<_>>().into_iter()
    }
}
