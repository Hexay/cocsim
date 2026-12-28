//! The order in which units left by deaths are born: each death adds its children at once, so birth order follows the
//! hits. A dying unit's death spell also takes effect immediately.
use super::env::BattleEnv;
use super::env_spell::build_killing;
use super::alloc::BirthAlloc;
use super::death::{run_deaths, spawners};
use super::tally::Tally;
use crate::image::Image;
use crate::hit_spell::HitCast;
use crate::mem::Ptr;
use crate::memory::Overlay;

/// The deaths of a run of ticks and the spell casts it left to build, in order.
#[derive(Clone, Default)]
pub struct Deaths {
    pub kills: Vec<Ptr>,
    pub casts: Vec<HitCast>,
    /// per cast, how many of `kills` came before it
    pub at: Vec<usize>,
}

impl Deaths {
    /// Appends what `env` queued.
    pub(super) fn take(&mut self, env: &mut BattleEnv) {
        let n = self.kills.len();
        self.at.extend(std::mem::take(&mut env.cast_kills).into_iter().map(|k| n + k));
        self.casts.extend(env.hit_casts.take().unwrap_or_default());
        self.kills.append(&mut env.kills);
    }

    /// The first `n` casts with every kill; the later casts stay.
    pub(super) fn split_casts(&mut self, n: usize) -> Deaths {
        Deaths { kills: std::mem::take(&mut self.kills), casts: self.casts.drain(..n).collect(), at: self.at.drain(..n).collect() }
    }

    /// Builds the casts on `img`; returns the objects built and every kill in order.
    pub(super) fn build(self, img: &mut Image, al: &dyn BirthAlloc, overlay: &Overlay, tally: &mut Tally) -> (Vec<Ptr>, Vec<Ptr>) {
        let mut born = Vec::new();
        let order = self.in_order(|cast, order| {
            let n = order.len();
            born.extend(build_killing(img, None, vec![cast], al, overlay, tally, order));
            if order.len() > n {
                tally.tick("a queued cast's first tick killed");
            }
        });
        (born, order)
    }

    /// Runs `first_tick` on each cast, where it adds its kills to the list; returns the list.
    pub(super) fn in_order(self, mut first_tick: impl FnMut(HitCast, &mut Vec<Ptr>)) -> Vec<Ptr> {
        let (mut order, mut done) = (Vec::new(), 0);
        for (cast, at) in self.casts.into_iter().zip(self.at) {
            order.extend(&self.kills[done..at]);
            done = at;
            first_tick(cast, &mut order);
        }
        order.extend(&self.kills[done..]);
        order
    }
}

/// `build_casts` where no `run_deaths` of the caller follows: with the children of the units the first ticks killed.
pub(super) fn build_casts_deaths(img: &mut Image, casts: Vec<HitCast>, al: &dyn BirthAlloc, overlay: &Overlay,
                                 tally: &mut Tally) -> Vec<Ptr> {
    if casts.is_empty() {
        return Vec::new();
    }
    let living = spawners(img, overlay);
    let mut kills = Vec::new();
    let mut born = build_killing(img, None, casts, al, overlay, tally, &mut kills);
    let kids = run_deaths(img, &in_kill_order(&living, &kills), None, overlay, al, tally);
    if !kids.is_empty() {
        tally.tick("a last cast's first tick left death spawns");
    }
    born.extend(kids);
    born
}

/// `parents` (GlobalID, address) in the order of `kills` (`BattleEnv::kills`); the ones it does not name come last, in
/// their own order.
pub(super) fn in_kill_order(parents: &[(u32, Ptr)], kills: &[Ptr]) -> Vec<(u32, Ptr)> {
    let mut v = parents.to_vec();
    v.sort_by_key(|p| kills.iter().position(|k| *k == p.1).unwrap_or(usize::MAX));
    v
}
