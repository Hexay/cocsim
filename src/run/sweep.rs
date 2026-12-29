//! Each character drops its dead summons from its list during its own update. A summon killed after its parent has
//! updated is dropped on the next logic step.
use super::env::BattleEnv;
use crate::image::Image;
use crate::mem::{ADDR_MASK, Mem, Ptr};
use crate::object::hp_0_test;
use crate::fast_hash::FastSet as HashSet;
use crate::writes::line_of;

/// The summons alive before 3c and what the ticks did to them.
pub struct Sweep {
    alive: Vec<Ptr>,
    /// the lines their `hp_0_test` reads
    lines: HashSet<u64>,
    /// killed in 3c, not swept yet: (summon, parent)
    killed: Vec<(Ptr, Ptr)>,
    /// swept by their parent's tick in this step
    pub now: Vec<Ptr>,
}

impl Sweep {
    /// `alive`: life.rs `summoned_alive` before 3c.
    pub fn new(alive: Vec<Ptr>) -> Self {
        Sweep { alive, lines: HashSet::default(), killed: Vec::new(), now: Vec::new() }
    }

    /// clocks.rs `character_ticks`: `ch` != 0 is a character about to tick (its sweep), 0 the end of a tick.
    pub fn seen(&mut self, env: &mut BattleEnv, ch: Ptr) {
        if ch != 0 {
            let (mine, rest): (Vec<(Ptr, Ptr)>, Vec<(Ptr, Ptr)>) =
                std::mem::take(&mut self.killed).into_iter().partition(|k| k.1 == ch);
            self.now.extend(mine.into_iter().map(|k| k.0));
            self.killed = rest;
            return;
        }
        if self.alive.is_empty() || env.m.writes.take_touches().is_some_and(|t| !t.iter().any(|l| self.lines.contains(l))) {
            return;
        }
        let mut still = Vec::with_capacity(self.alive.len());
        for &a in &self.alive {
            if hp_0_test(env, a).unwrap_or(true) {
                still.push(a);
            } else {
                let parent = env.ptr(a, 0x1e8, "char+0x1e8 parent").unwrap_or(0) & ADDR_MASK;
                self.killed.push((a, parent));
            }
        }
        self.lines.clear();
        for &a in &still {
            let hp = env.ptr(a, 0x48, "obj+0x48 hitpoint").unwrap_or(0);
            self.lines.extend([a + 0x34, a + 0x48, hp + 0x20].map(line_of));
        }
        self.alive = still;
    }

    /// The summons killed in 3c that their parent sweeps at its next logic step.
    pub fn next(self) -> Vec<Ptr> {
        self.killed.into_iter().map(|k| k.0).collect()
    }
}

/// The summons to unlist in this step's 3c: those dead before it (`dying`), those its ticks swept (`now`) and the
/// ones the previous step left (`carried`), each once (`done`: (address, GlobalID) already dropped from a list;
/// freed ones leave it).
pub fn to_unlist(img: &Image, dying: Vec<Ptr>, now: Vec<Ptr>, carried: Vec<Ptr>, done: &mut HashSet<(Ptr, u32)>)
                 -> Vec<Ptr> {
    let gid = |a: Ptr| img.objs.get(&a).and_then(|o| o.bytes.get(0x30..0x34)).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    done.retain(|&(a, g)| gid(a) == Some(g));
    dying.into_iter().chain(carried).chain(now).filter(|&a| gid(a).is_some_and(|g| done.insert((a, g)))).collect()
}
