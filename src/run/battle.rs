//! Runs a battle from its starting image and commands, frame by frame, up to sub-step `end`.
use super::battle_army::refuse;
use super::battle_close::close;
use super::battle_over::{Seen, over, start_timer};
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
use crate::walk_map::follow_walls;
use crate::setup::pool_alloc::PoolAlloc;
use crate::setup::statics::OwnStatics;
use serde_json::{Value, json};

/// battle log destruction % (19.32.4)
pub const LOG_PCT: u64 = 0x1f8;

/// Runs the battle to its own end (battle_over.rs), or to sub-step `stop` whatever the battle does; `observe(m, image)`
/// after every sub-step; a read of a freed object ends it too (`hard_stop`, strict_read.rs).
/// `own`: the static data its births are made from.
pub fn battle(mut img: Image, overlay: &Overlay, own: &OwnStatics, cmds: &mut Commands, stop: Option<u32>,
              mut observe: impl FnMut(u32, &Image)) -> Value {
    let al = PoolBirths::new(own.clone(), cmds.payload.clone());
    let late = PoolAlloc::late();
    seed_lists(&mut img, overlay);
    follow_walls(&mut img, overlay);
    let mut groups = Groups::default();
    let mut tally = Tally::default();
    let mut log = LogTrack::default();
    let mut huts = HutTrack::seeded(&mut img, overlay);
    let owned = Owned::new();
    let (mut army, mut seen, mut ended, mut refused) = (cmds.army.clone(), Seen::default(), None, Vec::new());
    let (mut end, mut hard, mut freed) = (0, None, crate::strict_read::Freed::new());
    freed.see(&img, 0);
    crate::strict_read::enable(true);
    while end < stop.unwrap_or(u32::MAX) {
        let m = end + 1;
        end = m;
        lend_buffers(&mut img, &al);
        if cmds.places.iter().any(|c| c.sub == m) {
            refused.extend(refuse(&mut img, overlay, cmds, &mut army, m, &mut tally));
            if cmds.places.iter().any(|c| c.sub == m) {
                start_timer(&mut img, overlay, &mut tally);
            }
        }
        let f = Fixed { cmds, overlay, owned: &owned };
        let c = Carried { img: &mut img, groups: &mut groups, tally: &mut tally, log: &mut log,
                          huts: &mut huts };
        run_frame(c, m, &f, &al, (&late, own), hero_deployed(cmds, m));
        if cmds.reveal.contains(&m) {
            reveal_heroes(&mut img, overlay, &mut tally);
        }
        if ended.is_none() {
            ended = over(&mut img, overlay, m, cmds.surrender == Some(m), &mut army, &mut seen, &mut tally).map(|e| (m, e));
            if ended.is_some() {
                close(&mut img, overlay, m, cmds, &al, &mut tally);
            }
        }
        for what in crate::strict_read::take_shells() {
            tally.tick(&format!("freed object's zeroed word read: {what}"));
        }
        if let Some(why) = freed.take(&img) {
            eprintln!("battle: hard stop at sub-step {m}: {why}");
            hard = Some(json!([m, why]));
            break;
        }
        freed.see(&img, m);
        observe(m, &img);
        if stop.is_none() && ended.is_some() {
            break;
        }
    }
    crate::strict_read::enable(false);
    let over = ended.map(|(m, e)| json!([m, e.name()]));
    json!({"end": end, "over": over, "hard_stop": hard, "refused": refused, "army": format!("{army:?}"),
                "result": result(&img),
                "stops": tally.stops(), "fallbacks": tally.fallbacks, "ticks": tally.ticks})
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
