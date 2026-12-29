//! A battle from its starting image and commands, played one sub-step at a time.
use super::battle_army::{Army, refuse};
use super::battle_close::close;
use super::battle_over::{End, Seen, over, start_timer};
use super::frame::{Carried, Fixed, run_frame, seed_lists};
use super::birth::level_mgr;
use super::cmd::Commands;
use super::hut::HutTrack;
use super::battle_log::LogTrack;
use super::place::hero_deployed;
use super::pool::PoolBirths;
use super::reveal::reveal_heroes;
use super::source::lend_buffers;
use super::team::town_halls;
use super::groups::Groups;
use super::pass::Owned;
use super::tally::{Tally, bytes};
use crate::image::Image;
use crate::mem::{ADDR_MASK, Ptr};
use crate::memory::Overlay;
use crate::strict_read::{self, Freed, Records};
use crate::walk_map::follow_walls;
use crate::setup::pool_alloc::PoolAlloc;
use crate::setup::statics::OwnStatics;
use serde_json::{Value, json};
use std::sync::Arc;

/// battle log destruction % (19.32.4)
pub const LOG_PCT: u64 = 0x1f8;

/// Everything a running battle holds. A clone plays on independently of the original, on any thread.
#[derive(Clone)]
pub struct Battle {
    pub(super) img: Image,
    pub(super) overlay: Arc<Overlay>,
    pub(super) cmds: Commands,
    pub(super) army: Army,
    pub(super) tally: Tally,
    /// the static data the reveal's objects are made from
    own: OwnStatics,
    al: PoolBirths,
    late: PoolAlloc,
    groups: Groups,
    log: LogTrack,
    huts: HutTrack,
    owned: Arc<Owned>,
    seen: Seen,
    freed: Freed,
    records: Records,
    end: u32,
    ended: Option<(u32, End)>,
    hard: Option<(u32, String)>,
    refused: Vec<(u32, u32, &'static str)>,
}

impl Battle {
    pub fn new(mut img: Image, overlay: Arc<Overlay>, own: OwnStatics, cmds: Commands) -> Battle {
        seed_lists(&mut img, &overlay);
        follow_walls(&mut img, &overlay);
        let huts = HutTrack::seeded(&mut img, &overlay);
        let mut freed = Freed::new();
        freed.see(&img, 0);
        strict_read::enable(true);
        let records = strict_read::take();
        Battle { al: PoolBirths::new(own.clone(), cmds.payload.clone()), late: PoolAlloc::late(), army: cmds.army.clone(),
                 img, overlay, cmds, own, huts, freed, records, tally: Tally::default(), groups: Groups::default(),
                 log: LogTrack::default(), owned: Arc::new(Owned::new()), seen: Seen::default(), end: 0, ended: None,
                 hard: None, refused: Vec::new() }
    }

    pub fn image(&self) -> &Image {
        &self.img
    }

    /// The sub-steps played.
    pub fn now(&self) -> u32 {
        self.end
    }

    /// The sub-step the battle ended in and why.
    pub fn ended(&self) -> Option<(u32, End)> {
        self.ended
    }

    /// The read of a freed object that stopped the battle (strict_read.rs).
    pub fn hard_stop(&self) -> Option<&str> {
        self.hard.as_ref().map(|h| h.1.as_str())
    }

    /// What makes the battle inexact, if anything: work left out, or a hard stop.
    pub fn failure(&self) -> Option<String> {
        let stops = || self.tally.stops().into_keys().collect::<Vec<_>>().join("; ");
        self.hard_stop().map(String::from).or_else(|| Some(stops()).filter(|s| !s.is_empty()))
    }

    /// `f` with this battle's strict-read records on the thread.
    pub(super) fn recorded<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        strict_read::put(std::mem::take(&mut self.records));
        let out = f(self);
        self.records = strict_read::take();
        out
    }

    /// Plays one sub-step, even after the battle's end; false when a hard stop left it incomplete.
    pub fn step(&mut self) -> bool {
        self.recorded(Self::advance)
    }

    fn advance(&mut self) -> bool {
        self.end += 1;
        let m = self.end;
        let Battle { img, overlay, cmds, army, tally, own, al, late, groups, log, huts, owned, .. } = self;
        lend_buffers(img, al);
        if cmds.places.iter().any(|c| c.sub == m) {
            self.refused.extend(refuse(img, overlay, cmds, army, m, tally));
            if cmds.places.iter().any(|c| c.sub == m) {
                start_timer(img, overlay, tally);
            }
        }
        let f = Fixed { cmds, overlay, owned };
        run_frame(Carried { img, groups, tally, log, huts }, m, &f, al, (late, own), hero_deployed(cmds, m));
        if cmds.reveal.contains(&m) {
            reveal_heroes(img, overlay, tally);
        }
        if self.ended.is_none() {
            self.ended = over(img, overlay, m, cmds.surrender == Some(m), army, &mut self.seen, tally).map(|e| (m, e));
            if self.ended.is_some() {
                close(img, overlay, m, cmds, al, tally);
            }
        }
        for what in strict_read::take_shells() {
            tally.tick(&format!("freed object's zeroed word read: {what}"));
        }
        if let Some(why) = self.freed.take(img) {
            eprintln!("battle: hard stop at sub-step {m}: {why}");
            self.hard = Some((m, why));
            return false;
        }
        self.freed.see(img, m);
        true
    }

    pub fn summary(&self) -> Value {
        json!({"end": self.end, "over": self.ended.map(|(m, e)| json!([m, e.name()])), "hard_stop": self.hard,
               "refused": self.refused, "army": format!("{:?}", self.army), "result": result(&self.img),
               "stops": self.tally.stops(), "fallbacks": self.tally.fallbacks, "ticks": self.tally.ticks})
    }
}

/// Plays the battle to its own end (battle_over.rs), or to sub-step `stop` whatever the battle does; `observe(m, image)`
/// after every complete sub-step.
pub fn play(b: &mut Battle, stop: Option<u32>, mut observe: impl FnMut(u32, &Image)) {
    while b.end < stop.unwrap_or(u32::MAX) && b.step() {
        observe(b.end, &b.img);
        if stop.is_none() && b.ended.is_some() {
            break;
        }
    }
}

/// Destruction percent and stars. The Town Hall counts as destroyed when none is left standing.
pub fn result(img: &Image) -> Value {
    let word = |a: Ptr, n: u64| bytes(img, a, n).map(|b| b.iter().rev().fold(0u64, |v, x| v << 8 | *x as u64));
    let log = level_mgr(img).and_then(|(level, _)| word(level + 0x40, 8)).map(|a| a & ADDR_MASK);
    let pct = log.and_then(|a| word(a + LOG_PCT, 4)).unwrap_or(0);
    let stands = |b: Ptr| word(b + 0x48, 8).and_then(|h| word((h & ADDR_MASK) + 0x20, 4)).is_some_and(|h| h as u32 as i32 > 0);
    let th = !town_halls(img).iter().any(|t| stands(t.1));
    let stars = th as u64 + if pct == 100 { 2 } else { (pct > 49) as u64 };
    json!({"pct": pct, "town_hall": th, "stars": stars})
}
