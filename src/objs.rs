//! The image's objects in address order, with a page table so that the object holding an address is one probe away.
//! Copies share the index and every object until one of them writes (`Arc::make_mut`). Objects do not overlap and keep
//! their length while they are held.
use super::image::Obj;
use super::objs_order::Order;
use std::iter::{Map, Zip};
use std::ops::Index;
use std::sync::Arc;

#[derive(Default, Clone)]
pub struct Objs {
    order: Arc<Order>,
    vals: Vec<Arc<Obj>>,
    joined: u64,
    stamp: u64,
    direct: u64,
    moves: u64,
    clock: u64,
    /// per object, `clock` at its last store
    written: Vec<u64>,
}

const PAGE: u32 = 12;

impl Objs {
    /// How many objects ever joined (this copy's history included).
    pub fn joined(&self) -> u64 {
        self.joined
    }

    /// Moves with every change but the stores of `holding_mut`.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// The position of the object starting at `k`, or where one would go.
    fn search(&self, k: u64) -> Result<usize, usize> {
        self.order.keys.binary_search(&k)
    }

    /// The last object starting at or before `a`, when it may hold `a`.
    #[inline]
    fn at(&self, a: u64) -> Option<usize> {
        let mut i = self.order.pages.get(a >> PAGE)? as usize;
        while self.order.keys[i] > a {
            i = i.checked_sub(1)?;
        }
        Some(i)
    }

    #[inline]
    fn exact(&self, k: u64) -> Option<usize> {
        self.at(k).filter(|&i| self.order.keys[i] == k)
    }

    /// A fixed set, in address order.
    pub fn of(it: impl Iterator<Item = (u64, Obj)>) -> Self {
        let (keys, vals): (Vec<u64>, Vec<Arc<Obj>>) = it.map(|(k, o)| (k, Arc::new(o))).unzip();
        let written = vec![0; keys.len()];
        let mut s = Objs { order: Arc::new(Order { of: vals.iter().map(|o| o.pool).collect(), keys, ..Default::default() }), vals, written, ..Default::default() };
        for i in 0..s.vals.len() {
            let (k, o) = (s.order.keys[i], s.vals[i].clone());
            Arc::make_mut(&mut s.order).join(o.pool, k);
            s.repage(k, o.bytes.len());
        }
        s
    }

    /// The start of the last object at or before `a`.
    pub fn before(&self, a: u64) -> Option<u64> {
        let i = self.at(a).or_else(|| self.order.keys.partition_point(|&k| k <= a).checked_sub(1))?;
        Some(self.order.keys[i])
    }

    /// Whether an object holds a byte of the line of `n` bytes at `a`, a multiple of `n`; `n` divides a page.
    pub fn touches(&self, a: u64, n: u64) -> bool {
        self.at(a + n - 1).is_some_and(|i| self.order.keys[i] + self.vals[i].bytes.len() as u64 > a)
    }

    /// The object at position `i`.
    #[inline]
    pub fn nth(&self, i: usize) -> &Obj {
        &self.vals[i]
    }

    /// (start, object) of the object holding `a`.
    #[inline]
    pub fn holding(&self, a: u64) -> Option<(u64, &Obj)> {
        let i = self.at(a)?;
        let (k, o) = (self.order.keys[i], &*self.vals[i]);
        (a - k < o.bytes.len() as u64).then_some((k, o))
    }

    /// For `Image`'s stores, which see to what was read from the bytes themselves.
    #[inline]
    pub(super) fn holding_mut(&mut self, a: u64) -> Option<(u64, &mut Obj)> {
        let i = self.at(a)?;
        let k = self.order.keys[i];
        (a - k < self.vals[i].bytes.len() as u64).then(|| (k, self.touch(i)))
    }

    #[inline]
    pub fn get(&self, k: &u64) -> Option<&Obj> {
        self.exact(*k).map(|i| &*self.vals[i])
    }

    /// How often an object joined or left: positions hold between two.
    pub fn moves(&self) -> u64 {
        self.moves
    }

    /// Advances with every store, and `written(i)` is its value at the last store into the object at position `i`.
    pub fn clock(&self) -> u64 {
        self.clock
    }

    pub fn written(&self, i: usize) -> u64 {
        self.written[i]
    }

    pub fn position(&self, k: u64) -> Option<usize> {
        self.exact(k)
    }

    #[inline]
    fn touch(&mut self, i: usize) -> &mut Obj {
        self.clock += 1;
        self.written[i] = self.clock;
        Arc::make_mut(&mut self.vals[i])
    }

    /// How often an object was handed out to write, or replaced.
    pub fn direct(&self) -> u64 {
        self.direct
    }

    pub fn get_mut(&mut self, k: &u64) -> Option<&mut Obj> {
        self.stamp += 1;
        self.direct += 1;
        self.exact(*k).map(|i| self.touch(i))
    }

    pub fn contains_key(&self, k: &u64) -> bool {
        self.exact(*k).is_some()
    }

    pub fn len(&self) -> usize {
        self.vals.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vals.is_empty()
    }

    pub fn iter(&self) -> Iter<'_> {
        let held: fn(&Arc<Obj>) -> &Obj = |o| o;
        self.order.keys.iter().zip(self.vals.iter().map(held))
    }

    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &u64> {
        self.order.keys.iter()
    }

    pub fn values(&self) -> impl DoubleEndedIterator<Item = &Obj> {
        self.vals.iter().map(|o| &**o)
    }

    /// The addresses of pool `p`, in order; the same allocation for as long as no object of the pool joins or leaves.
    pub fn pool(&self, p: u8) -> Arc<Vec<u64>> {
        self.order.pools.iter().find(|e| e.0 == p).map(|e| e.1.clone()).unwrap_or_default()
    }

    /// Pool `p`'s objects, by address.
    pub fn of_pool(&self, p: u8) -> impl DoubleEndedIterator<Item = (&u64, &Obj)> {
        let keys = self.order.pools.iter().find(|e| e.0 == p).map_or(&[][..], |e| &e.1[..]);
        keys.iter().map(|k| (k, &self[k]))
    }

    /// The objects of several pools, by address.
    pub fn of_pools(&self, pools: &[u8]) -> impl DoubleEndedIterator<Item = (&u64, &Obj)> {
        let mut any = [false; 256];
        pools.iter().for_each(|&p| any[p as usize] = true);
        self.order.of.iter().zip(self.order.keys.iter().zip(&self.vals)).filter(move |e| any[*e.0 as usize]).map(|(_, (k, o))| (k, &**o))
    }

    /// Whether both hold one unwritten copy of the object at `k`.
    pub fn shares(&self, other: &Objs, k: u64) -> bool {
        match (self.exact(k), other.exact(k)) {
            (Some(i), Some(j)) => Arc::ptr_eq(&self.vals[i], &other.vals[j]),
            _ => false,
        }
    }

    pub fn insert(&mut self, k: u64, o: Obj) -> Option<Obj> {
        self.insert_shared(k, Arc::new(o)).map(Arc::unwrap_or_clone)
    }

    fn insert_shared(&mut self, k: u64, o: Arc<Obj>) -> Option<Arc<Obj>> {
        self.stamp += 1;
        self.clock += 1;
        let (len, pool) = (o.bytes.len(), o.pool);
        match self.search(k) {
            Ok(i) => {
                self.direct += 1;
                self.written[i] = self.clock;
                let old = std::mem::replace(&mut self.vals[i], o);
                if old.pool != pool {
                    let order = Arc::make_mut(&mut self.order);
                    order.leave(old.pool, k);
                    order.join(pool, k);
                    order.of[i] = pool;
                }
                self.repage(k, len.max(old.bytes.len()));
                Some(old)
            }
            Err(i) => {
                self.joined += 1;
                self.moves += 1;
                self.written.insert(i, self.clock);
                let order = Arc::make_mut(&mut self.order);
                order.keys.insert(i, k);
                order.of.insert(i, pool);
                order.pages.shift(i as u32, 1);
                order.join(pool, k);
                self.vals.insert(i, o);
                self.repage(k, len);
                None
            }
        }
    }

    pub fn remove(&mut self, k: &u64) -> Option<Obj> {
        let i = self.exact(*k)?;
        self.stamp += 1;
        self.moves += 1;
        self.written.remove(i);
        let old = self.vals.remove(i);
        let order = Arc::make_mut(&mut self.order);
        order.keys.remove(i);
        order.of.remove(i);
        order.pages.shift(i as u32 + 1, -1);
        order.leave(old.pool, *k);
        self.repage(*k, old.bytes.len());
        Some(Arc::unwrap_or_clone(old))
    }

    /// Looks up again the pages that `len` bytes at `k` touch.
    fn repage(&mut self, k: u64, len: usize) {
        let order = Arc::make_mut(&mut self.order);
        for page in k >> PAGE..=(k + (len as u64).max(1) - 1) >> PAGE {
            let last = order.keys.partition_point(|&x| x >> PAGE <= page).checked_sub(1).filter(|&i| {
                (order.keys[i] + (self.vals[i].bytes.len() as u64).max(1) - 1) >> PAGE >= page
            });
            order.pages.set(page, last.map(|i| i as u32));
        }
    }

    pub fn get_or_insert_with(&mut self, k: u64, f: impl FnOnce() -> Obj) -> &mut Obj {
        if !self.contains_key(&k) {
            self.insert(k, f());
        }
        self.get_mut(&k).expect("just inserted")
    }

    pub fn retain(&mut self, mut keep: impl FnMut(&u64, &Obj) -> bool) {
        let gone: Vec<u64> = self.iter().filter(|(k, o)| !keep(k, o)).map(|(k, _)| *k).collect();
        for k in gone {
            self.remove(&k);
        }
    }
}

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

#[cfg(test)]
#[path = "objs_tests.rs"]
mod tests;
