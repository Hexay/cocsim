//! Battle setup: builds the starting state from a replay's JSON, following the game's own load path.
pub mod alloc;
pub mod building;
pub mod castle;
mod combat_load;
pub mod guardian;
pub mod hero;
pub mod level;
pub mod pool_alloc;
pub mod reveal;
pub mod special;
pub mod station;
pub mod statics;
pub mod trap;
mod upgrade;
pub mod variant;
pub mod weapon;

use super::image::{Image, Obj};
use super::mem::{Ptr, R};
use super::memory::{Memory, Overlay};
use alloc::{Alloc, Statics};
use serde_json::Value;
use statics::OwnStatics;
use std::collections::BTreeMap;

/// The image under construction and what stopped (a stop leaves the object's remaining words zero).
pub struct Setup<'a> {
    pub img: Image,
    pub overlay: &'a Overlay,
    pub alloc: &'a dyn Alloc,
    pub statics: &'a dyn Statics,
    pub stops: BTreeMap<String, usize>,
}

impl<'a> Setup<'a> {
    pub fn new(overlay: &'a Overlay, alloc: &'a dyn Alloc, statics: &'a dyn Statics) -> Self {
        Setup { img: Image::default(), overlay, alloc, statics, stops: BTreeMap::new() }
    }

    /// A zeroed object of `pool` at `at` (`len` bytes); false when the allocator gave none.
    pub fn make(&mut self, at: Option<(Ptr, usize)>, pool: u8) -> Option<Ptr> {
        let (a, len) = at?;
        self.img.objs.get_or_insert_with(a, ||Obj { pool, bytes: vec![0; len] });
        Some(a)
    }

    /// The static data head of `gid` joins the image (its address is the allocator's); returns the address.
    pub fn def(&mut self, gid: u32) -> Option<Ptr> {
        let (a, head) = self.statics.def(gid)?;
        self.img.defs.entry(a).or_insert(head);
        Some(a)
    }

    /// Runs one setup step. Its writes are kept only if it succeeds, and a failure is tallied under `what`.
    pub fn stage(&mut self, what: &str, f: impl FnOnce(&mut Memory) -> R<()>) -> bool {
        let res = {
            let mut env = Memory::new(&self.img, self.overlay, None);
            f(&mut env).map(|()| std::mem::take(&mut env.writes))
        };
        match res {
            Ok(w) => {
                for (a, v) in w {
                    self.img.poke(a, v);
                }
                true
            }
            Err(e) => {
                *self.stops.entry(format!("{what}: {}", e.0)).or_default() += 1;
                false
            }
        }
    }
}

/// The image after the level load (before sub-step 1) of replay document `replay` (the client's replay JSON:
/// "level", "attacker", "defender", "cmd").
pub fn build<'a>(replay: &Value, overlay: &'a Overlay, alloc: &'a dyn Alloc, statics: &'a dyn Statics) -> Setup<'a> {
    let mut s = Setup::new(overlay, alloc, statics);
    let lv = level::make_level(&mut s, replay);
    if let Some(lv) = lv {
        for b in replay["level"]["buildings"].as_array().into_iter().flatten() {
            building::load_building(&mut s, &lv, b);
        }
        // the visible ones (a Giga Bomb); the hidden wait for command 7080
        for t in replay["level"]["traps"].as_array().into_iter().flatten() {
            trap::load_trap(&mut s, &lv, t);
        }
        // the buildings' loadingFinished comes before the hero flags'
        guardian::load_guardians(&mut s, &lv, replay);
        hero::spawn_heroes(&mut s, &lv, replay);
        post_load(&mut s);
        count_level(&mut s, &lv);
        reveal::start_regular(&mut s, &lv, replay);
    }
    s
}

fn count_level(s: &mut Setup, lv: &level::Lv) {
    let blds = buildings(s);
    s.stage("building count", |c| level::count_buildings(c, lv.level, &blds));
}

/// `build` on own static data with the Crafting Stations (`abilities`: the `.abilities.json`): the tick-0 image, in
/// `alloc`'s addresses, and what stopped.
pub fn start_image(replay: &Value, overlay: &Overlay, alloc: &dyn Alloc, own: &OwnStatics, abilities: Option<&Value>)
                   -> (Image, BTreeMap<String, usize>) {
    let mut s = build(replay, overlay, alloc, own);
    s.img.defs = Default::default();
    own.seed(&mut s.img);
    if let Some(v) = abilities {
        station::load_stations(&mut s, v);
    }
    special::load_specials(&mut s, replay);
    (s.img, s.stops)
}

fn buildings(s: &Setup) -> Vec<Ptr> {
    s.img.objs.iter().filter(|(_, o)| o.pool == building::BUILDING).map(|(a, _)| *a).collect()
}

/// Runs each building's post-load step.
fn post_load(s: &mut Setup) {
    let ths = super::run::team::town_halls(&s.img);
    let th = |i: i32| ths.iter().find(|t| t.0 as i32 == i).map_or(0, |t| t.1);
    for b in buildings(s) {
        s.stage("building post-load", |c| super::post_load::turret_at_load(c, b, th));
    }
}
