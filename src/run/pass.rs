//! One logic sub-step: each combat updates in the game's order, seeing what earlier ones wrote. An update that cannot
//! complete takes its fields from the recorded next state.
use super::env::BattleEnv;
use super::env_forget::forget_freed;
use super::env_move::lay_paths;
use super::env_shot::add_births;
use super::env_slow::apply_slows;
use super::groups::Groups;
use super::own;
use super::sub::{Lists, SubOut};
use super::pass_heap::PassHeap;
use super::pass_hp::{hitpoint_list, land_hits, run_hitpoints};
use super::guardian::order_movers;
use super::pass_move::run_movers;
pub use super::pass_order::order;
pub(super) use super::pass_order::{hitpoint_order, team};
use super::tally::Tally;
use crate::check_spawning::Kid;
use crate::image::Image;
use crate::combat_tick::{Tick, combat_tick};
use crate::mem::Ptr;
use crate::memory::{Memory, Overlay, data_ctx};
use crate::fast_hash::FastSet as HashSet;

/// One entry of combat component list 1.
#[derive(Clone, Copy)]
pub struct Entry {
    pub combat: Ptr,
    pub owner: Ptr,
    pub pool: u8,
    pub gid: u32,
}

/// Byte offsets of the owned words (combat, hitpoint), shared by every pass.
pub struct Owned(Vec<u64>, pub(super) Vec<u64>);

impl Owned {
    pub fn new() -> Self {
        Owned(own::owned_bytes_of(own::FIELDS), own::owned_bytes_of(own::HP_FIELDS))
    }
}

impl Default for Owned {
    fn default() -> Self {
        Self::new()
    }
}

pub(super) fn copy_bytes(dst: &mut Image, src: &Image, combat: Ptr, offs: &[u64]) {
    let Some(o) = src.objs.get(&combat) else { return };
    let Some(d) = dst.objs.get(&combat).filter(|d| !d.bytes.same(&o.bytes)) else { return };
    let offs = offs.iter().filter(|&&off| (off as usize) < o.bytes.len());
    let differ: Vec<u64> = offs.filter(|&&off| d.bytes.get(off as usize) != Some(&o.bytes[off as usize])).copied().collect();
    for off in differ {
        dst.poke(combat + off, o.bytes[off as usize]);
    }
}

/// `src`'s byte at `a` into `dst`, when both hold it and it differs.
pub(super) fn copy_byte(dst: &mut Image, src: &Image, a: u64) {
    let Some(b) = src.byte(a) else { return };
    if dst.byte(a) != Some(b) {
        dst.poke(a, b);
    }
}

/// Pointers carry an allocator tag in the top byte, so a pointer to the same address takes the recorded tag.
fn retag(img: &mut Image, t1: &Image, list: &[Entry]) {
    let tag = |o: &crate::image::Obj, off: u64| o.bytes.get(off as usize..off as usize + 8).map(|b| (b[..7].to_vec(), b[7]));
    for e in list {
        let (Some(o), Some(n)) = (img.objs.get(&e.combat), t1.objs.get(&e.combat)) else { continue };
        if o.bytes.same(&n.bytes) {
            continue;
        }
        let differ: Vec<(u64, u8)> = own::instances_of(own::FIELDS).filter(|f| f.1 == 8).filter_map(|(off, _)| {
            let ((p, a), (c, b)) = (tag(o, off)?, tag(n, off)?);
            (p == c && a != b).then_some((e.combat + off + 7, b))
        }).collect();
        for (a, b) in differ {
            img.poke(a, b);
        }
    }
}

pub struct Step<'a> {
    pub tick: u32,
    pub img_t: &'a Image,
    pub t1: &'a Image,
    pub overlay: &'a Overlay,
}

/// (pass image, unlanded writes, the tick's casts, its planned children: the hook takes those it builds, the rest
/// join the pass's `spawns`, tally)
pub type AfterTick<'a> = dyn FnMut(&mut Image, &mut PassHeap, Vec<crate::hit_spell::HitCast>, &mut Vec<(Ptr, Kid)>,
                                   &mut Tally) + 'a;

/// Runs the logic pass on top of the sub-step pass. Returns the next state and the troops to summon, and calls
/// `after_tick` after each combat.
pub fn run_pass(s: &Step, owned: &Owned, tally: &mut Tally, l: &Lists, mut sub: SubOut, groups: &mut Groups,
                after_tick: &mut AfterTick) -> (Image, Vec<(Ptr, Kid)>) {
    let mut spawns = std::mem::take(&mut sub.spawns);
    // an object freed this sub-step is gone from the pass image (s.t1); it does not tick
    let same = std::ptr::eq(s.img_t, s.t1);
    let live = |e: &Entry| same || s.t1.objs.contains_key(&e.owner);
    let list = &l.combats.iter().copied().filter(live).collect::<Vec<_>>();
    let mut hps: Vec<Entry> = hitpoint_list(s.img_t).into_iter().filter(live).collect();
    hitpoint_order(s.img_t, &mut hps);
    let mut movers: Vec<Entry> = l.movers.iter().copied().filter(live).collect();
    order_movers(s.img_t, &mut movers);
    let mut img = groups.spares.copy(s.t1);
    if !same {
        list.iter().for_each(|e| copy_bytes(&mut img, s.img_t, e.combat, &owned.0));
        hps.iter().for_each(|e| copy_bytes(&mut img, s.img_t, e.combat, &owned.1));
    }
    let mut heap = PassHeap::new(&mut img, &sub.writes);
    lay_paths(&mut img, std::mem::take(&mut sub.laid));
    add_births(&mut img, std::mem::take(&mut sub.born));
    apply_slows(&mut img, std::mem::take(&mut sub.slows));
    // Handed over before the pass, because a recall ability opened earlier in the sub-step may close within it.
    super::recall::hand_over(&mut img, std::mem::take(&mut sub.recalls));
    let mut stepped = HashSet::default();
    forget_freed(s, list, &mut img, &mut heap, tally, &mut groups.cand_lists, &mut groups.chains);
    for e in list {
        let mut env = BattleEnv::new(Memory::new(&img, s.overlay, data_ctx(&img, e.combat)));
        let lent = heap.lend(&mut env.m.writes);
        env.cand_lists = std::mem::take(&mut groups.cand_lists);
        env.chains = std::mem::take(&mut groups.chains);
        let chains_before = env.chains.get(&e.combat).cloned();
        env.hp_t = Some(s.img_t);
        env.t1 = Some(s.t1);
        (env.births, env.recall_lists, env.frame_counted, env.lands_here) = (true, true, true, true);
        (env.cc_slots, env.hit_casts) = (Some(Vec::new()), Some(Vec::new()));
        let r = combat_tick(&mut env, e.combat);
        let (stores, fb) = (heap.take_back(&mut env.m.writes, lent), std::mem::take(&mut env.fallbacks));
        let (laid, born, slows) = (std::mem::take(&mut env.laid), std::mem::take(&mut env.born),
                                   std::mem::take(&mut env.slows));
        let (mut kids, recalls) = (std::mem::take(&mut env.spawns), std::mem::take(&mut env.recalls));
        let kills = std::mem::take(&mut env.kills);
        let cc = env.cc_slots.take().unwrap_or_default();
        let cast = env.hit_casts.take().unwrap_or_default();
        env.summons.iter().for_each(|_| tally.lost("spell summon", "unsupported outside the spell step"));
        groups.cand_lists = std::mem::take(&mut env.cand_lists);
        if r.is_err() {
            env.restore_chains(e.combat, chains_before);
        }
        groups.chains = std::mem::take(&mut env.chains);
        drop(env);
        tally.fallbacks(&fb);
        match r {
            Ok(t) => {
                match &t {
                    Tick::Picked => tally.tick("picked, whole tail"),
                    Tick::TailStopped(m) => {
                        tally.tick("picked, tail stopped on a missing input");
                        tally.abort(m);
                    }
                    Tick::Cleared => tally.tick("cleared"),
                    Tick::Idle(w) => tally.tick(w),
                }
                heap.land(&mut img, stores);
                lay_paths(&mut img, laid);
                add_births(&mut img, born);
                super::recall::hand_over(&mut img, recalls);
                cc.iter().for_each(|(bk, slots)| super::bunker::set_slots(&mut img, *bk, slots));
                apply_slows(&mut img, slows);
                stepped.insert(e.combat);
                heap.kills.extend(kills);
                after_tick(&mut img, &mut heap, cast, &mut kids, tally);
                spawns.extend(kids);
            }
            Err(m) => {
                tally.tick("missing input");
                tally.abort(&m.0);
                copy_bytes(&mut img, s.t1, e.combat, &owned.0);
            }
        }
    }
    let mut heap = heap.bytes;
    groups.harvest(&img, &heap, list, &stepped);
    tally.fallbacks(&groups.notes());
    run_hitpoints(s, &mut img, &hps, tally, &mut heap, (&mut spawns, &mut groups.pass_deaths));
    land_hits(&mut img, s, &hps, &heap);
    run_movers(s, &mut img, &movers, &sub.ran, tally);
    retag(&mut img, s.t1, list);
    (img, spawns)
}
