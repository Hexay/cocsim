//! Objects created partway through a sub-step are built at once, so later steps of the same sub-step see and update
//! them.
use super::env_slow::apply_slows;
use super::env::BattleEnv;
use super::env_fire::LOGIC_SPELL;
use super::env_hit::SHADOW;
use super::env_spell::build_into;
use super::alloc::BirthAlloc;
use super::death::{spawn_early, stage_deaths};
use super::spawn::{BornIn, build_spawns, newborn_substep};
use super::summon::build_summons;
use super::kill_order::in_kill_order;
use super::own;
use super::pass::Entry;
use super::sub::{SubOut, by_gid, stage};
use super::tally::Tally;
use crate::check_spawning::Kid;
use crate::image::Image;
use crate::fast_hash::FastSet;
use crate::hit_spell::HitCast;
use crate::mem::Ptr;
use crate::memory::{Memory, Overlay};
use crate::projectile::projectile_step;
use crate::projectile_land::arrive_tail;
use crate::spell_summon::Summon;
use crate::spell_tick::spell_tick;
use crate::stage_lay::with_hits_laid;
use std::cell::OnceCell;
use std::collections::HashSet;

/// What a stage queued: troop releases, one spell tick's pulses and 2a's spell casts; every call also builds the
/// children of the spawners the stage killed so far.
#[derive(Default)]
pub(super) struct Queued {
    spawns: Vec<(Ptr, Kid)>,
    pulses: Vec<Summon>,
    casts: Vec<HitCast>,
    /// per cast, how many of `spawns` were queued before it
    cast_after: Vec<usize>,
    /// queued in 2a: the characters born take a 2a tick
    in_2a: bool,
}

/// Splits `spawns` into those queued before the first cast and after each one, so their births interleave in the right
/// order.
pub(super) fn by_cast<T>(mut spawns: Vec<T>, cast_after: &[usize]) -> (Vec<T>, Vec<Vec<T>>) {
    let mut rest: Vec<Vec<T>> = cast_after.iter().rev().map(|&k| spawns.split_off(k.min(spawns.len()))).collect();
    rest.reverse();
    (spawns, rest)
}

/// Where in the sub-step `stage_build` runs.
pub(super) enum At {
    Moves,
    Spell,
    Shot,
}

/// Builds the queued objects and returns the new state, or None when there was nothing to build.
pub(super) type Summoner<'b> = dyn FnMut(&Image, &mut SubOut, Queued, &mut Tally) -> Option<Image> + 'b;

/// What the stage queued at `at` is built and the rest of the sub-step runs on the image with the
/// newborns (kept in `slot`).
pub(super) fn stage_build<'a>(env: &mut BattleEnv<'a>, f: &mut Summoner, at: At, slot: &'a OnceCell<Image>,
                              tally: &mut Tally) {
    let spawns = std::mem::take(&mut env.spawns);
    let q = match at {
        At::Moves => Queued { spawns, casts: env.hit_casts.as_mut().map(std::mem::take).unwrap_or_default(),
                              cast_after: std::mem::take(&mut env.cast_after), in_2a: true, ..Default::default() },
        At::Spell => Queued { spawns, pulses: std::mem::take(&mut env.summons), ..Default::default() },
        At::Shot => Queued { spawns, ..Default::default() },
    };
    let mut out = SubOut { writes: std::mem::take(&mut env.m.writes), kills: std::mem::take(&mut env.kills),
                           slows: std::mem::take(&mut env.slows), ..Default::default() };
    let built = f(env.m.img, &mut out, q, tally);
    (env.m.writes, env.kills) = (out.writes, out.kills);
    env.slows.extend(out.slows);
    env.born.extend(out.born);
    env.recalls.extend(out.recalls);
    if let Some(n) = built {
        rebase(env, slot.get_or_init(|| n));
    }
}

fn rebase<'a>(env: &mut BattleEnv<'a>, img: &'a Image) {
    let mut m = Memory::new(img, env.m.overlay, env.m.data.take());
    m.writes = std::mem::take(&mut env.m.writes);
    env.m = m;
    (env.hp_t, env.t1, env.roster) = (Some(img), Some(img), None);
}

/// One image slot per call of `stage_build`.
pub(super) fn slots(n: usize) -> Vec<OnceCell<Image>> {
    (0..n).map(|_| OnceCell::new()).collect()
}

/// 2b's walk over `spells`, one image slot each.
#[allow(clippy::too_many_arguments)]
pub(super) fn walk_spells<'a>(env: &mut BattleEnv<'a>, tally: &mut Tally, ran: &mut FastSet<Ptr>,
                              spells: &[Entry], slots: &'a [OnceCell<Image>], f: &mut Summoner) {
    for (sp, slot) in spells.iter().zip(slots) {
        stage(env, tally, ran, sp, "spell tick", &[(sp.combat, own::SPELL_FIELDS)], |c| spell_tick(c, sp.combat));
        // A spell cast here joins the end of the spell list and is reached in the same walk.
        env.casts_reach_2b();
        stage_build(env, f, At::Spell, slot, tally);
    }
}

/// A bouncing shot waits for the units spawned by its hit before choosing where to bounce, since it may bounce to one
/// of them.
#[allow(clippy::too_many_arguments)]
pub(super) fn walk_shot<'a>(env: &mut BattleEnv<'a>, tally: &mut Tally, ran: &mut FastSet<Ptr>, p: &Entry,
                            slot: &'a OnceCell<Image>, f: &mut Summoner) {
    env.tail = Some(0);
    stage(env, tally, ran, p, "projectile step", &[(p.combat, own::PROJ_FIELDS)], |c| projectile_step(c, p.combat));
    stage_build(env, f, At::Shot, slot, tally);
    if env.tail.take() == Some(p.combat) {
        stage(env, tally, ran, p, "projectile tail", &[(p.combat, own::PROJ_FIELDS)],
              |c| arrive_tail(c, p.combat, false, false));
    }
}

/// The spells 2a's casts added to `before`'s, in list order.
pub(super) fn cast_spells(now: &Image, before: &Image) -> Vec<Entry> {
    by_gid(now, LOGIC_SPELL, 0x1c0).into_iter().filter(|e| !before.objs.contains_key(&e.combat)).collect()
}

/// The sub-step's stage births: `parents` are the sub-step's spawners; built characters join `kids`, built spells
/// `spells`, parents whose children were built `done` (the later death paths skip them).
pub(super) struct StageBirths<'a> {
    pub al: &'a dyn BirthAlloc,
    pub overlay: &'a Overlay,
    pub troops: &'a [(u32, i32)],
    pub parents: &'a [(u32, Ptr)],
    pub kids: Vec<Ptr>,
    pub spells: Vec<Ptr>,
    pub done: HashSet<Ptr>,
}

/// Lets the units built for `queue` read the slows of this stage. They stay queued: adding one again changes nothing.
fn show_slows<T>(n: &mut Image, out: &SubOut, queue: &[T]) {
    if !queue.is_empty() {
        apply_slows(n, out.slows.clone());
    }
}

impl StageBirths<'_> {
    /// Builds on a copy of `cur` that includes the stage's writes so far.
    pub fn build(&mut self, cur: &Image, out: &mut SubOut, q: Queued, t: &mut Tally) -> Option<Image> {
        let dead = self.fresh_deaths(cur, out);
        if q.spawns.is_empty() && q.pulses.is_empty() && q.casts.is_empty() && dead.is_empty() {
            return None;
        }
        let mut n = cur.clone();
        let (al, overlay) = (self.al, self.overlay);
        let (first, rest) = by_cast(q.spawns, &q.cast_after);
        let mut born = self.release(&mut n, out, first, t);
        show_slows(&mut n, out, &q.pulses);
        born.extend(with_hits_laid(&mut n, &mut out.writes, SHADOW,
                                   |img| build_summons(img, q.pulses, al, overlay, t)));
        born.extend(self.orphans(&mut n, out, dead, t));
        let mut casts = q.casts;
        let mut rest = rest.into_iter();
        let mut ticked = 0;
        loop {
            for h in casts {
                born.extend(self.cast(&mut n, out, h, t));
                born.extend(self.release(&mut n, out, rest.next().unwrap_or_default(), t));
            }
            if !q.in_2a || ticked == born.len() {
                break;
            }
            casts = with_hits_laid(&mut n, &mut out.writes, SHADOW, |img| newborn_substep(img, overlay, &born[ticked..], t));
            ticked = born.len();
        }
        let (spells, kids): (Vec<Ptr>, Vec<Ptr>) = born.into_iter()
            .partition(|a| n.objs.get(a).is_some_and(|o| o.pool == LOGIC_SPELL));
        self.spells.extend(spells);
        self.kids.extend(kids);
        Some(n)
    }

    fn release(&mut self, n: &mut Image, out: &mut SubOut, spawns: Vec<(Ptr, Kid)>, t: &mut Tally) -> Vec<Ptr> {
        let (al, overlay, troops) = (self.al, self.overlay, self.troops);
        show_slows(n, out, &spawns);
        with_hits_laid(n, &mut out.writes, SHADOW,
                       |img| build_spawns(img, spawns, BornIn::Stage, overlay, al, troops, t))
    }

    /// One 2a cast with its own first tick, and the children of the spawners it killed.
    fn cast(&mut self, n: &mut Image, out: &mut SubOut, h: HitCast, t: &mut Tally) -> Vec<Ptr> {
        let at = n.clone();
        let mut born = build_into(n, Some((&at, &mut *out)), vec![h], self.al, self.overlay, t);
        let dead = self.fresh_deaths(&at, out);
        born.extend(self.orphans(n, out, dead, t));
        born
    }

    fn fresh_deaths(&self, img: &Image, out: &SubOut) -> HashSet<Ptr> {
        stage_deaths(img, self.parents, &out.writes).difference(&self.done).copied().collect()
    }

    fn orphans(&mut self, n: &mut Image, out: &mut SubOut, dead: HashSet<Ptr>, t: &mut Tally) -> Vec<Ptr> {
        if dead.is_empty() {
            return Vec::new();
        }
        let (al, overlay, parents) = (self.al, self.overlay, in_kill_order(self.parents, &out.kills));
        show_slows(n, out, &parents);
        let born = with_hits_laid(n, &mut out.writes, SHADOW,
                                   |img| spawn_early(img, &parents, &dead, overlay, al, t, None));
        self.done.extend(dead);
        born
    }
}
