//! Keeps the member lists of unit groups, such as the Grand Warden's, between samples. A list whose length no longer
//! matches the recorded count is dropped.
use super::env_shot::RUN_HEAP;
use super::pass::Entry;
use super::tally::bytes;
use crate::image::Image;
use crate::mem::{ADDR_MASK, Ptr};
use crate::writes::{Cover, Writes};
use crate::fast_hash::{FastMap as HashMap, FastSet as HashSet};

#[derive(Default, Clone)]
pub struct Groups {
    lists: HashMap<Ptr, Vec<Ptr>>,
    notes: Vec<String>,
    /// the +0x220 candidate lists (env_forget.rs), carried the same way
    pub cand_lists: HashMap<Ptr, Vec<Ptr>>,
    /// the chain objects of combat +0x480 (env_chain.rs)
    pub chains: HashMap<Ptr, Vec<crate::chain::Chain>>,
    /// Kills and spell casts from the late hitpoint ticks. A death can cast its `SelfSpell`.
    pub pass_deaths: super::kill_order::Deaths,
    /// Summons killed after their parent's sweep leave its list on its next logic step. Also holds those already
    /// dropped.
    pub unlist_next: Vec<Ptr>,
    pub unlisted: HashSet<(Ptr, u32)>,
}

fn word(img: &Image, a: u64, n: u64) -> Option<u64> {
    bytes(img, a, n).map(|b| b.iter().rev().fold(0u64, |v, x| v << 8 | *x as u64))
}

/// The combats whose +0x380 array is not allocated.
pub(super) fn no_array(img: &Image) -> Vec<Ptr> {
    let mut v: Vec<Ptr> = [12, 17].iter().flat_map(|&p| img.objs.of_pool(p))
        .filter(|(_, o)| o.bytes.len() >= 0x390 && o.bytes[0x380..0x388] == [0; 8]).map(|(c, _)| *c).collect();
    v.sort_unstable();
    v
}

pub(super) fn set_array(img: &mut Image, combat: Ptr, a: u64) {
    if let Some(o) = img.objs.get_mut(&combat) {
        o.bytes[0x380..0x388].copy_from_slice(&a.to_le_bytes());
    }
}

fn count(img: &Image, combat: Ptr) -> Option<i32> {
    word(img, combat + 0x38c, 4).map(|v| v as u32 as i32)
}

fn array(img: &Image, combat: Ptr) -> Option<Ptr> {
    word(img, combat + 0x380, 8).map(|v| v & ADDR_MASK).filter(|&a| a != 0)
}

impl Groups {
    /// Every carried list into a write map at its combat's +0x380 array in `img`.
    pub fn seed(&self, img: &Image, writes: &mut Writes) {
        for (&combat, list) in &self.lists {
            let Some(arr) = array(img, combat) else { continue };
            for (k, p) in list.iter().enumerate() {
                writes.store(arr + 8 * k as u64, 8, *p);
            }
        }
    }

    /// Saves each ticked combat's group list after the pass.
    pub fn harvest(&mut self, img: &Image, heap: &Writes, list: &[Entry], stepped: &HashSet<Ptr>) {
        for e in list {
            let prev = self.lists.remove(&e.combat);
            let n1 = count(img, e.combat);
            // A group array created by the simulator, such as a placed hero's, is already up to date in the image.
            let own = |arr: u64| img.objs.get(&arr).is_some_and(|o| o.pool == RUN_HEAP);
            let read = |a: u64, own: bool| -> Option<Ptr> {
                let heap_word = match heap.cover(a, 8) {
                    Cover::All(v) => Some(v),
                    _ => None,
                };
                heap_word.or_else(|| own.then(|| word(img, a, 8)).flatten()).map(|v| v & ADDR_MASK)
            };
            let port = match (count(img, e.combat), array(img, e.combat)) {
                (Some(n), Some(arr)) if n >= 1 && stepped.contains(&e.combat) =>
                    (0..n as u64).map(|k| read(arr + 8 * k, own(arr))).collect::<Option<Vec<Ptr>>>(),
                _ => None,
            };
            if let Some(m) = port.filter(|m| Some(m.len() as i32) == n1) {
                self.lists.insert(e.combat, m);
                continue;
            }
            // neither rebuilt nor pruned (count unchanged): the list is the one from before
            if let Some(p) = prev.filter(|p| n1 == Some(p.len() as i32)) {
                self.lists.insert(e.combat, p);
                self.notes.push("group members kept across the pass (count unchanged, no rebuild)".into());
            }
        }
    }

    pub fn notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }
}
