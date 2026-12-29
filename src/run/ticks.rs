//! Updates the objects after combat. A character created by a building's update takes its own update in the same step,
//! but one created by a character's does not.
use super::clocks::{character_ticks, structure_ticks};
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::env_slow::SlowAdd;
use super::alloc::BirthAlloc;
use super::recall::RecallOp;
use super::spawn::{BornIn, build_spawns};
use super::sweep::Sweep;
use super::kill_order::Deaths;
use super::pass::Step;
use super::sub::Lists;
use super::tally::Tally;
use crate::char_state::no_clip_tick;
use crate::check_spawning::Kid;
use crate::clocks::character_clocks;
use crate::image::Image;
use crate::mem::Ptr;
use crate::memory::{Memory, Overlay};
use crate::proximity::proximity_tick;
use crate::troop_aura::{aura_gid, troop_aura};
use crate::writes::Writes;

/// What the object updates produced: writes, kills, spell casts, Phoenix hatches, evolutions and ability releases.
pub(super) struct ObjectTicks {
    pub writes: Writes,
    pub deaths: Deaths,
    pub hatched: Vec<Vec<u8>>,
    pub evolved: Vec<Ptr>,
    pub released: Vec<(Ptr, Kid)>,
    pub slows: Vec<SlowAdd>,
    pub recalls: Vec<RecallOp>,
    /// how many casts and `released` the buildings' ticks made
    early: (usize, usize),
}

pub(super) fn run_object_ticks(s: &Step, l: &Lists, sweep: &mut Sweep, tally: &mut Tally) -> ObjectTicks {
    let mut env = BattleEnv::new(Memory::new(s.t1, s.overlay, None));
    env.hp_t = Some(s.img_t);
    env.t1 = Some(s.t1);
    env.hit_casts = Some(Vec::new());
    (env.hatch_births, env.frame_counted, env.recall_lists, env.lands_here) = (true, true, true, true);
    // the end of 3b (component list 19): after the moves, before the characters' ages advance
    for e in l.clocks.chars.iter().chain(l.clocks.able_buildings()).filter(|e| s.t1.objs.contains_key(&e.owner)) {
        if let Err(m) = env.attempt(|c| proximity_tick(c, e.owner)) {
            tally.abort(&format!("ability proximity test: {}", m.0));
        }
    }
    let mut ran = Default::default();
    structure_ticks(&mut env, s, tally, &mut ran, &l.clocks, &mut |e, ch| sweep.seen(e, ch));
    let early = (env.hit_casts.as_ref().map_or(0, Vec::len), env.spawns.len());
    character_ticks(&mut env, s, tally, &mut ran, &l.clocks, &mut |e, ch| sweep.seen(e, ch));
    for e in l.clocks.chars.iter().filter(|e| s.t1.objs.contains_key(&e.owner)) {
        // most characters have none: no `attempt` (it copies the pass's writes) for them
        let gid = aura_gid(&mut env, e.owner).unwrap_or(0);
        if gid == 0 {
            continue;
        }
        if let Err(m) = env.attempt(|c| troop_aura(c, e.owner, gid)) {
            tally.abort(&format!("character tick troop aura: {}", m.0));
        }
    }
    tally.fallbacks(&std::mem::take(&mut env.fallbacks));
    let mut deaths = Deaths::default();
    deaths.take(&mut env);
    ObjectTicks {
        writes: std::mem::take(&mut env.m.writes),
        deaths,
        hatched: std::mem::take(&mut env.born),
        evolved: std::mem::take(&mut env.evolves),
        released: std::mem::take(&mut env.spawns),
        slows: std::mem::take(&mut env.slows),
        recalls: std::mem::take(&mut env.recalls),
        early,
    }
}

impl ObjectTicks {
    /// Builds what the buildings' ticks made on `img`, where every tick's writes are laid, and gives its characters
    /// their tick. Approximation: this runs after the older characters' ticks.
    pub fn build_early(&mut self, img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, troops: &[(u32, i32)],
                       tally: &mut Tally) -> Vec<Ptr> {
        let released: Vec<(Ptr, Kid)> = self.released.drain(..self.early.1).collect();
        let (mut born, kills) = self.deaths.split_casts(self.early.0).build(img, al, overlay, tally);
        self.deaths.kills = kills;
        born.extend(build_spawns(img, released, BornIn::Stage, overlay, al, troops, tally));
        newborn_ticks(img, overlay, &born, tally);
        born
    }
}

/// Runs the object update of the characters in `born`.
pub(super) fn newborn_ticks(img: &mut Image, overlay: &Overlay, born: &[Ptr], tally: &mut Tally) {
    for &ch in born.iter().filter(|a| img.objs.get(a).is_some_and(|o| o.pool == 0)).collect::<Vec<_>>() {
        let got = {
            let now = &*img;
            let mut env = BattleEnv::new(Memory::new(now, overlay, None));
            (env.hp_t, env.t1) = (Some(now), Some(now));
            (env.hatch_births, env.frame_counted) = (true, true);
            env.attempt(|c| character_clocks(c, ch).and_then(|()| no_clip_tick(c, ch)))
                .map(|()| std::mem::take(&mut env.m.writes))
        };
        match got {
            Ok(w) => w.into_iter().for_each(|(a, b)| {
                img.poke(a & !SHADOW, b);
            }),
            Err(e) => tally.lost("newborn object tick", &e.0),
        }
    }
}
