//! Makes units forget a target that has been removed from the battle, before any of them updates. It also drops the
//! object from their candidate lists.
use super::env::BattleEnv;
use super::env_fire::LOGIC_SPELL;
use super::pass::{Entry, Step};
use super::pass_heap::PassHeap;
use super::tally::Tally;
use crate::chain::Chain;
use crate::image::Image;
use crate::find_target::smart_healer_gate;
use crate::mem::{Mem, Ptr, R, missing};
use crate::object::hitpoint_getter;
use crate::object_removed::{character_removed, movement_removed, projectile_removed, spell_removed};
use crate::memory::{Memory, data_ctx};
use crate::target_forget::{CANDIDATES, ForgetCalls, forget, forget_targets};
use crate::fast_hash::FastMap as HashMap;

const TRAP: u8 = 2;
/// The `freed_teams` entry of a trap: it has no hitpoints, so no list holds it.
const FREED_TRAP: i32 = -1;

impl ForgetCalls for BattleEnv<'_> {
    fn object_list(&mut self, combat: Ptr, base: u64) -> R<Vec<Ptr>> {
        // the group array is readable only where groups.rs laid a carried list (the sub-step seed)
        if base != CANDIDATES {
            return self.ptr_list(combat, base, base + 0xc, "combat+0x380 group members (not carried)");
        }
        let n = self.i32(combat, base + 0xc, "combat+0x22c candidates")?;
        match self.cand_lists.get(&combat) {
            Some(v) if v.len() as i32 == n => Ok(v.clone()),
            _ => missing("combat+0x220 candidates (not recorded, no supported gather of this length)"),
        }
    }
    fn set_object_list(&mut self, combat: Ptr, base: u64, items: &[Ptr]) -> R<()> {
        if base != CANDIDATES {
            let data = self.ptr(combat, base, "combat+0x380 group members")?;
            for (i, &p) in items.iter().enumerate() {
                self.write(data + 8 * i as u64, 8, p, "no combat+0x380 group member word")?;
            }
            return self.set_i32(combat, base + 0xc, items.len() as i32, "no combat+0x38c group count word");
        }
        self.cand_lists.insert(combat, items.to_vec());
        self.set_i32(combat, base + 0xc, items.len() as i32, "no combat+0x22c candidates word")
    }
    fn list_drop(&mut self, combat: Ptr, base: u64, obj: Ptr) -> R<()> {
        let n = self.i32(combat, base + 0xc, "combat+0x22c candidates")?;
        let tracked = self.cand_lists.get(&combat).is_some_and(|v| v.len() as i32 == n);
        let freed = self.freed_teams.as_ref().and_then(|t| t.get(&obj).copied());
        if freed == Some(FREED_TRAP) {
            return Ok(());
        }
        let Some(team) = freed.filter(|_| base == CANDIDATES && !tracked) else {
            let items = self.object_list(combat, base)?;
            if items.contains(&obj) {
                let kept: Vec<Ptr> = items.into_iter().filter(|&p| p != obj).collect();
                self.set_object_list(combat, base, &kept)?;
            }
            return Ok(());
        };
        let owner = self.ptr(combat, 8, "combat+0x8 owner")?;
        let oh = hitpoint_getter(self, owner)?;
        if oh == 0 {
            return missing("combat+0x220 candidates (untracked; owner without hitpoints)");
        }
        let same = self.i32(oh, 0x14, "hitpoint+0x14 team")? == team;
        if same == smart_healer_gate(self, combat)? {
            self.cand_lists.remove(&combat);
            self.set_i32(combat, base + 0xc, n - 1, "no combat+0x22c candidates word (untracked)")?;
        }
        Ok(())
    }
    fn hop_lists_forget(&mut self, combat: Ptr, obj: Ptr) -> R<()> {
        self.chains_forget(combat, obj)
    }
}

/// Objects of `pools` that are gone, or replaced under another id, by the next sample.
fn freed(s: &Step, pools: &[u8]) -> Vec<Ptr> {
    let gid = |b: &[u8]| b.get(0x30..0x34).map(|w| u32::from_le_bytes(w.try_into().unwrap()));
    let mut v: Vec<Ptr> = s.img_t.objs.of_pools(pools)
        .filter(|(a, o)| !s.t1.objs.shares(&s.img_t.objs, **a) && s.t1.objs.get(a).is_none_or(|n| gid(&n.bytes) != gid(&o.bytes)))
        .map(|(a, _)| *a).collect();
    v.sort_unstable();
    v
}

/// If forgetting fails for one combat, only its target fields are cleared.
#[allow(clippy::too_many_arguments)]
pub fn forget_freed(s: &Step, list: &[Entry], img: &mut Image, heap: &mut PassHeap, tally: &mut Tally,
                    cands: &mut HashMap<Ptr, Vec<Ptr>>, chains: &mut HashMap<Ptr, Vec<Chain>>) {
    let spells = freed(s, &[LOGIC_SPELL]);
    if !spells.is_empty() {
        shots_forget(s, &spells, img, heap, tally);
    }
    let gone = freed(s, &[0, 2]);
    for &obj in &gone {
        cands.remove(&obj);
    }
    if gone.is_empty() {
        return;
    }
    let mut m = Memory::new(s.img_t, s.overlay, None);
    let teams: HashMap<Ptr, i32> = gone.iter().filter_map(|&o| {
        if s.img_t.objs.get(&o)?.pool == TRAP {
            return Some((o, FREED_TRAP));
        }
        let hp = hitpoint_getter(&mut m, o).ok().filter(|&h| h != 0)?;
        Some((o, m.i32(hp, 0x14, "hitpoint+0x14 team").ok()?))
    }).collect();
    for e in list {
        let mut env = BattleEnv::new(Memory::new(img, s.overlay, data_ctx(img, e.combat)));
        let lent = heap.lend(&mut env.m.writes);
        env.cand_lists = std::mem::take(cands);
        env.chains = std::mem::take(chains);
        env.freed_teams = Some(teams.clone());
        // per object: a list read that stops still lets go of the target words (else a later strike reads a freed
        // object)
        for &o in &gone {
            if let Err(m) = env.attempt(|env| forget(env, e.combat, o)) {
                tally.lost("target forget stopped", &m.0);
                if let Err(m) = env.attempt(|env| forget_targets(env, e.combat, o)) {
                    tally.lost("target words stopped", &m.0);
                }
            }
        }
        let stores = heap.take_back(&mut env.m.writes, lent);
        *cands = std::mem::take(&mut env.cand_lists);
        *chains = std::mem::take(&mut env.chains);
        drop(env);
        heap.land(img, stores);
    }
    objects_forget(s, &gone, img, heap, tally);
}

/// The shots of ended spells lose their source.
fn shots_forget(s: &Step, spells: &[Ptr], img: &mut Image, heap: &mut PassHeap, tally: &mut Tally) {
    let shots: Vec<Ptr> = img.objs.of_pools(&[1]).map(|(a, _)| *a).collect();
    let mut env = BattleEnv::new(Memory::new(img, s.overlay, None));
    let lent = heap.lend(&mut env.m.writes);
    for (&shot, &spell) in shots.iter().flat_map(|p| spells.iter().map(move |g| (p, g))) {
        if let Err(m) = env.attempt(|env| projectile_removed(env, shot, spell)) {
            tally.lost("object forget stopped", &m.0);
        }
    }
    let stores = heap.take_back(&mut env.m.writes, lent);
    drop(env);
    heap.land(img, stores);
}

/// Other cleanup when an object is removed. A dead character leaves its summon lists on its first dead tick, but a
/// timed hero past its show time stays listed by its parent.
fn objects_forget(s: &Step, gone: &[Ptr], img: &mut Image, heap: &mut PassHeap, tally: &mut Tally) {
    let mut env = BattleEnv::new(Memory::new(img, s.overlay, None));
    // the freed objects' last words: a death of this sub-step's stage set the clock in the pass's writes
    let mut old = Memory::new(s.img_t, s.overlay, None);
    old.writes = heap.bytes.clone();
    let lent = heap.lend(&mut env.m.writes);
    let mut objs: Vec<(Ptr, u8)> = img.objs.iter().map(|(a, o)| (*a, o.pool)).collect();
    objs.sort_unstable();
    for &obj in gone {
        let listed = old.i32(obj, 0x130, "char+0x130 dead clock").is_ok_and(|t| t & 0x3f != 0);
        let parent = old.ptr(obj, 0x1e8, "char+0x1e8 parent").unwrap_or(0);
        for &(a, pool) in &objs {
            let r = match pool {
                0 => character_removed(&mut env, a, obj, listed && parent == a),
                1 => projectile_removed(&mut env, a, obj),
                14 => movement_removed(&mut env, a, obj),
                LOGIC_SPELL => spell_removed(&mut env, a, obj),
                _ => continue,
            };
            if let Err(m) = r {
                tally.lost(&format!("pool {pool} object removed stopped"), &m.0);
            }
        }
    }
    let stores = heap.take_back(&mut env.m.writes, lent);
    drop(env);
    heap.land(img, stores);
}
