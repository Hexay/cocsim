//! Values from the CSV files: globals, weapon data by owner GlobalID and level, and building and
//! character data by GlobalID.
use super::columns::{Columns, Shared};
use super::fast_hash::FastMap;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Default)]
pub struct Overlay {
    pub globals: FastMap<u64, i64>,
    pub data: Shared<FastMap<u32, Columns<Vec<i64>>>>,
    pub bdata: Shared<FastMap<u32, Columns<i64>>>,
    /// PreferredTarget gid per character GlobalID and level (preferences.rs).
    pub prefs: HashMap<u32, Vec<u32>>,
    /// PreferredMovementTarget (movement +0x170) gid per character GlobalID and level (preferences.rs).
    pub move_prefs: HashMap<u32, Vec<u32>>,
    /// Defending hero flags by hero data GlobalID, as (tile x, tile y, width, height).
    pub hero_flags: HashMap<u32, [i32; 4]>,
    /// Town Hall level of the home player.
    pub home_town_hall: Option<i32>,
    /// Town Hall level of the attacking player, from 0, and the number of Town Hall levels.
    pub attacker_town_hall: Option<(i32, i32)>,
    /// For each attacking hero, the DPS of each equipped item at its level.
    pub hero_gear: HashMap<u32, Vec<i32>>,
    /// The same items' main ability GlobalID and its heal on activation at that level.
    pub hero_gear_heal: HashMap<u32, Vec<(u32, i32)>>,
    /// For each defending Builder, the level sub-step at which its waypoint list was built.
    pub wander_steps: HashMap<u32, i32>,
    /// Building GlobalID to the weapon data GlobalID of its weapon mode.
    pub weapons: HashMap<u32, u32>,
    /// The attacking avatar's hero kits (the plan's `kits`), for a hero the run copies (copies.rs).
    pub kits: Vec<super::hero_kit::HeroKit>,
    /// The attacking player's troop levels, for units a spell's first tick releases.
    pub troops: Vec<(u32, i32)>,
    /// The home player's troop levels, used by defenders' abilities.
    pub home_troops: Vec<(u32, i32)>,
}

impl Overlay {
    pub fn from_json(v: &Value) -> Overlay {
        let num = |s: &String| s.parse::<u64>().unwrap_or(0);
        let mut o = Overlay::default();
        for (k, x) in v["globals"].as_object().into_iter().flatten() {
            o.globals.insert(num(k), x.as_i64().unwrap_or(0));
        }
        for (gid, cols) in v["bdata"].as_object().into_iter().flatten() {
            let row = o.bdata.entry(num(gid) as u32).or_default();
            for (off, x) in cols.as_object().into_iter().flatten() {
                row.insert(num(off), x.as_i64().unwrap_or(0));
            }
        }
        for (gid, cols) in v["data"].as_object().into_iter().flatten() {
            let row = o.data.entry(num(gid) as u32).or_default();
            for (off, lv) in cols.as_object().into_iter().flatten() {
                row.insert(num(off), lv.as_array().into_iter().flatten().map(|x| x.as_i64().unwrap_or(0)).collect());
            }
        }
        let levels = |key: &str| -> HashMap<u32, Vec<u32>> {
            v[key].as_object().into_iter().flatten().map(|(gid, lv)| {
                (num(gid) as u32, lv.as_array().into_iter().flatten().map(|x| x.as_u64().unwrap_or(0) as u32).collect())
            }).collect()
        };
        o.prefs = levels("prefs");
        o.move_prefs = levels("move_prefs");
        o
    }
}
