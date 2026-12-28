//! The command that reveals hidden buildings and traps, fills the Clan Castle, recounts the buildings and marks the
//! battle started.
use super::level::Lv;
use super::{Setup, building, castle, trap};
use crate::char_ctor::w8;
use crate::mem::Ptr;
use serde_json::Value;

/// One revealed object: its JSON id and, when every stage ran, the objects it made (a stop leaves none behind).
pub struct Revealed {
    pub id: u32,
    pub made: Option<Vec<Ptr>>,
}

fn stops(s: &Setup) -> usize {
    s.stops.values().sum()
}

fn one(s: &mut Setup, id: u32, f: impl FnOnce(&mut Setup)) -> Revealed {
    let before: Vec<Ptr> = s.img.objs.keys().copied().collect();
    let n = stops(s);
    f(s);
    let new: Vec<Ptr> = s.img.objs.keys().copied().filter(|a| before.binary_search(a).is_err()).collect();
    if stops(s) != n {
        for a in &new {
            s.img.objs.remove(a);
        }
        return Revealed { id, made: None };
    }
    Revealed { id, made: Some(new) }
}

/// matchType of an unranked multiplayer battle
pub const REGULAR: i32 = 1;

/// A regular battle has no reveal command: everything is listed in the level, the castle fills at load and the battle
/// counts as started.
pub fn start_regular(s: &mut Setup, lv: &Lv, replay: &Value) {
    let revealed = replay["cmd"].as_array().into_iter().flatten().any(|c| c["ct"] == 7080);
    if revealed || replay["level"]["matchType"].as_i64() != Some(REGULAR as i64) {
        return;
    }
    castle::fill_castle(s, &replay["defender"]["alliance_units"]);
    s.stage("battle started", |c| w8(c, lv.level + 0x47e, 1));
}

pub fn reveal(s: &mut Setup, lv: &Lv, cmd: &Value) -> Vec<Revealed> {
    let ths = crate::run::team::town_halls(&s.img);
    let th = move |i: i32| ths.iter().find(|t| t.0 as i32 == i).map_or(0, |t| t.1);
    let id = |j: &Value| j["id"].as_u64().unwrap_or(0) as u32;
    let mut out = Vec::new();
    for j in cmd["bu"].as_array().into_iter().flatten() {
        out.push(one(s, id(j), |s| {
            building::load_building(s, lv, j);
            let bld = s.alloc.object(building::BUILDING, id(j)).map_or(0, |a| a.0);
            s.stage("building post-load", |c| crate::post_load::turret_at_load(c, bld, &th));
        }));
    }
    for j in cmd["tr"].as_array().into_iter().flatten() {
        out.push(one(s, id(j), |s| trap::load_trap(s, lv, j)));
    }
    castle::fill_castle(s, &cmd["au"]);
    super::count_level(s, lv);
    s.stage("battle started", |c| w8(c, lv.level + 0x47e, 1));
    out
}
