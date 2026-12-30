//! One sub-step of the battle. Some stages run every sub-step, the rest only on logic ticks, and each builds the units
//! it creates.
use super::env_hit::SHADOW;
use super::env_move::lay_paths;
use super::env_spell::build_into;
use super::env_shot::add_births;
use super::env_slow::{apply_slows, tick_slows};
use super::alloc::BirthAlloc;
use super::bunker::run_bunkers;
use super::death::{newborn_pass, run_deaths, spawn_early, spawners, stage_deaths};
use super::evolve::evolve_children;
use super::free_objects::{drop_spent, free_dropped, held_auras, remove_parts, spent, summoning};
use super::grant::build_grants;
use super::hut::HutTrack;
use super::life::{dying, summoned_alive, unlist};
use super::sweep::{Sweep, to_unlist};
use super::portal::{Payload, run_portals};
use super::recall::hand_over;
use super::spawn::{BornIn, build_spawns};
use super::stage::{Queued, StageBirths};
use super::summon::build_summons;
use super::ticks::{ObjectTicks, run_object_ticks};
use super::trap::{run_traps, run_triggers};
use super::groups::Groups;
use super::kill_order::{Deaths, in_kill_order};
use super::pass::{Owned, Step, run_pass};
use super::sub::{SubOut, lists, run_substep};
use super::tally::Tally;
use crate::check_spawning::Kid;
use crate::image::Image;
use crate::mem::Ptr;
use crate::hit_spell::HitCast;
use crate::memory::Overlay;
use crate::spell_summon::Summon;
use crate::stage_lay::with_stage_laid;
use super::pass_heap::{PassHeap, build_in_pass};
use std::collections::HashSet;

/// What the births of the sub-step need: their addresses (alloc.rs) and the avatars' units.
pub(super) struct Births<'a> {
    pub al: &'a dyn BirthAlloc,
    pub cc: &'a [(u32, i32)],
    pub troops: &'a [(u32, i32)],
    pub payload: &'a Payload,
    pub born: &'a mut Vec<u64>,
    pub huts: &'a mut HutTrack,
}

/// One client sub-step `m` on the free-run image: 2a-2e every sub-step, 3b on a logic one (the bunkers after the
/// pass, bunker.rs). `freed` leave before the pass, which forgets them (3a, env_forget.rs). Returns the
/// sub-step's HitSpell casts and SummonTroop pulses (pure).
#[allow(clippy::too_many_arguments)]
pub(super) fn advance(img: &mut Image, groups: &mut Groups, m: u32, overlay: &Overlay, owned: &Owned, tally: &mut Tally,
                      bb: Births) -> (Vec<HitCast>, Vec<Summon>) {
    let l = lists(img);
    let parents = spawners(img, overlay);
    let auras = held_auras(img);
    let mut casts: Vec<HitCast>;
    let mut summons: Vec<Summon>;
    let mut grants;
    let mut sb = StageBirths { al: bb.al, overlay, troops: bb.troops, parents: &parents,
                               kids: Vec::new(), spells: Vec::new(), done: HashSet::new() };
    let mut out = {
        let mut summon = |cur: &Image, o: &mut SubOut, q: Queued, t: &mut Tally| sb.build(cur, o, q, t);
        let s = Step { tick: m, img_t: img, t1: img, overlay };
        run_substep(&s, &l, tally, groups, &mut summon)
    };
    let (mut kids, mut cast_2a, done) = (sb.kids, sb.spells, sb.done);
    // on a logic sub-step the children join the pass's input only, as the stage's death spawns: their 3b ticks are
    // `newborn_pass`'s
    let mut rebased = out.rebased.take();
    if let Some(n) = rebased.as_mut().filter(|_| m & 3 == 0) {
        cast_2a = with_stage_laid(n, &mut out.writes, SHADOW, |n| drop_spent(n, overlay, cast_2a));
    }
    bb.born.extend(cast_2a);
    if let Some(n) = rebased.take_if(|_| m & 3 != 0) {
        *img = n;
    }
    let next = {
        let s = Step { tick: m, img_t: img, t1: img, overlay };
        casts = std::mem::take(&mut out.casts);
        summons = std::mem::take(&mut out.summons);
        grants = std::mem::take(&mut out.grants);
        if m & 3 == 0 {
            // Casts are built first so that target gathering sees what they create.
            let cast = std::mem::take(&mut casts);
            let mut base = rebased.or_else(|| (!(cast.is_empty() && grants.is_empty())).then(|| groups.spares.copy(img)));
            let cast_born = base.as_mut().map_or_else(Vec::new, |pre| {
                let made = build_into(pre, Some((img, &mut out)), cast, bb.al, overlay, tally);
                bb.born.extend(build_grants(pre, std::mem::take(&mut grants), bb.al, overlay, tally));
                drop_spent(pre, overlay, made)
            });
            let freed = spent(img, overlay, &out.writes, tally);
            let lent = summoning(img, &out.writes, &freed, &summons);
            let mut t1 = (base.is_some() || !freed.is_empty()).then(|| {
                let mut t = base.take().unwrap_or_else(|| groups.spares.copy(img));
                freed.iter().for_each(|a| {
                    t.objs.remove(a);
                });
                t
            });
            let early = stage_deaths(img, &parents, &out.writes);
            let mut pups = std::mem::take(&mut kids);
            let fresh: HashSet<u64> = early.difference(&done).copied().collect();
            if !fresh.is_empty() {
                let pre = t1.get_or_insert_with(|| groups.spares.copy(img));
                pups.extend(spawn_early(pre, &in_kill_order(&parents, &out.kills), &fresh,overlay, bb.al, tally, Some(&out.writes)));
            }
            let (kids, spells): (Vec<u64>, Vec<u64>) = cast_born.into_iter()
                .partition(|a| t1.as_ref().is_some_and(|t| is_char(t, *a)));
            pups.extend(kids);
            bb.born.extend(spells);
            let s = Step { t1: t1.as_ref().unwrap_or(img), ..s };
            let released = std::mem::take(&mut out.spawns);
            groups.pass_deaths = Deaths::default();
            // Units spawned by one combat's kill are added before the next combat updates.
            let mut early = early;
            let mut mid = Vec::new();
            let (img_t, pass_born) = (s.img_t, &mut *bb.born);
            let mut after_tick = |img: &mut Image, heap: &mut PassHeap, cast: Vec<HitCast>, kids: &mut Vec<(Ptr, Kid)>,
                                  tally: &mut Tally| {
                // Released units are added at once, so later combats can target them.
                if !kids.is_empty() {
                    mid.extend(build_spawns(img, std::mem::take(kids), BornIn::Stage, overlay, bb.al, bb.troops, tally));
                }
                if !cast.is_empty() {
                    let made = build_in_pass(img, img_t, heap, cast, bb.al, overlay, tally);
                    let (kids, spells): (Vec<u64>, Vec<u64>) = made.into_iter().partition(|a| is_char(img, *a));
                    mid.extend(kids);
                    pass_born.extend(spells);
                }
                let left: Vec<(u32, u64)> = parents.iter().filter(|p| !early.contains(&p.1)).copied().collect();
                let dead = stage_deaths(img, &left, &heap.bytes);
                if !dead.is_empty() {
                    mid.extend(spawn_early(img, &in_kill_order(&left, &heap.kills), &dead, overlay, bb.al, tally, None));
                    early.extend(dead);
                }
            };
            let (mut n, spawns) = run_pass(&s, owned, tally, &l, out, groups, &mut after_tick);
            let hp_deaths = std::mem::take(&mut groups.pass_deaths);
            t1.into_iter().for_each(|t| groups.spares.retire(t));
            for &a in &freed {
                remove_parts(&mut n, a, img);
            }
            Ok((n, early, pups, mid, spawns, released, lent, hp_deaths))
        } else {
            Err(out)
        }
    };
    match next {
        Ok((mut n, early, pups, mid, spawns, released, lent, hp_deaths)) => {
            // A new spell takes its first tick at once, so its stun or slow counts down once this sub-step.
            let (made, kills) = hp_deaths.build(&mut n, bb.al, overlay, tally);
            let (kids, spells): (Vec<u64>, Vec<u64>) = made.into_iter().partition(|a| is_char(&n, *a));
            bb.born.extend(spells);
            let cast_kids = newborn_pass(&mut n, overlay, kids, false, tally);
            // Death spawns join in the same sub-step as the killing hit.
            let mut new = if pups.is_empty() { pups } else { newborn_pass(&mut n, overlay, pups, true, tally) };
            new.extend(cast_kids);
            if !mid.is_empty() {
                new.extend(newborn_pass(&mut n, overlay, mid, false, tally));
            }
            let late: Vec<(u32, u64)> = parents.iter().filter(|p| !early.contains(&p.1)).copied().collect();
            new.extend(run_deaths(&mut n, &in_kill_order(&late, &kills), Some(&early), overlay, bb.al,tally));
            // releases after 2a's (stage.rs takes those): 2c, a newborn shot's hit
            let released = build_spawns(&mut n, released, BornIn::Stage, overlay, bb.al, bb.troops, tally);
            new.extend(newborn_pass(&mut n, overlay, released, true, tally));
            new.extend(build_spawns(&mut n, spawns, BornIn::Pass, overlay, bb.al,bb.troops, tally));
            // the spell step's summons came before the pass (and before 3a: a spell it removed lends its words)
            let gone: Vec<u64> = lent.iter().map(|(a, _)| *a).collect();
            n.objs.extend(lent);
            let kids = build_summons(&mut n, std::mem::take(&mut summons), bb.al,overlay, tally);
            gone.iter().for_each(|a| {
                n.objs.remove(a);
            });
            new.extend(newborn_pass(&mut n, overlay, kids, true, tally));
            new.extend(run_bunkers(&mut n, overlay, bb.al,bb.cc, bb.payload, tally));
            // A spawned defender updates in the sub-step it appears.
            new.extend(bb.huts.tick(&mut n, m, bb.al,overlay, tally));
            let out = super::guardian::tick(&mut n, img, bb.al, overlay, tally);
            // 3c ticks the newborns too
            let l = if new.is_empty() && !out { l } else { lists(&n) };
            bb.born.extend(new);
            run_triggers(&mut n, overlay, tally);
            let s = Step { tick: m, img_t: &n, t1: &n, overlay };
            let removed = dying(&n);
            let mut sweep = Sweep::new(summoned_alive(&n));
            let living = spawners(&n, overlay);
            let mut ticks = run_object_ticks(&s, &l, &mut sweep, tally);
            n.lay_all(&ticks.writes, SHADOW);
            apply_slows(&mut n, std::mem::take(&mut ticks.slows));
            hand_over(&mut n, std::mem::take(&mut ticks.recalls));
            bb.born.extend(ticks.build_early(&mut n, overlay, bb.al, bb.troops, tally));
            let ObjectTicks { deaths, hatched, evolved, released, .. } = ticks;
            casts.extend(deaths.casts);
            // Units killed by their own update, such as by using up their attacks, are seen as dead on the next step.
            let living: Vec<_> = living.into_iter().filter(|p| !evolved.contains(&p.1)).collect();
            bb.born.extend(run_deaths(&mut n, &in_kill_order(&living, &deaths.kills), None, overlay, bb.al, tally));
            add_births(&mut n, hatched);
            bb.born.extend(build_spawns(&mut n, released, BornIn::Stage, overlay, bb.al, bb.troops, tally));
            bb.born.extend(evolve_children(&mut n, &evolved, overlay, bb.al, tally));
            let now = std::mem::take(&mut sweep.now);
            let carried = std::mem::replace(&mut groups.unlist_next, sweep.next());
            to_unlist(&n, removed, now, carried, &mut groups.unlisted).into_iter().for_each(|g| unlist(&mut n, g));
            // LogicTrap::tick runs after the characters and buildings: its newborns and statuses tick next step
            tick_slows(&mut n);
            bb.born.extend(run_traps(&mut n, overlay, bb.al, bb.troops, tally));
            groups.spares.retire(std::mem::replace(img, n));
        }
        // hit words carry the SHADOW bit (env_hit.rs): on a non-logic sub-step they land as they are
        Err(out) => {
            img.lay_all(&out.writes, SHADOW);
            bb.born.extend(std::mem::take(&mut kids));
            lay_paths(img, out.laid);
            add_births(img, out.born);
            hand_over(img, out.recalls);
            apply_slows(img, out.slows);
            bb.born.extend(build_grants(img, grants, bb.al,overlay, tally));
            let left: Vec<(u32, u64)> = parents.iter().filter(|p| !done.contains(&p.1)).copied().collect();
            bb.born.extend(run_deaths(img, &in_kill_order(&left, &out.kills), None, overlay, bb.al,tally));
            bb.born.extend(build_spawns(img, out.spawns, BornIn::Stage, overlay, bb.al, bb.troops, tally));
            // before the next 3a frees the siege
            run_portals(img, overlay, bb.payload, tally);
        }
    }
    free_dropped(img, &auras, tally);
    (casts, summons)
}

fn is_char(img: &Image, a: u64) -> bool {
    img.objs.get(&a).is_some_and(|o| o.pool == 0)
}
