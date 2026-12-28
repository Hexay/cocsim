//! What a battle adds to the tables: hero flags and the attacking heroes' equipment.
use super::memory::Overlay;
use serde_json::Value;

/// GlobalID of the first Town Hall level.
const TOWN_HALL: u32 = 14_000_000;

fn ints(r: &Value) -> Vec<i64> {
    r.as_array().into_iter().flatten().map(|x| x.as_i64().unwrap_or(0)).collect()
}

impl Overlay {
    /// Adds the raid's hero equipment: `{"dps": [[hero gid, dps, ...], ...], "heal": [[hero gid, [main ability gid,
    /// heal], ...], ...]}`.
    pub fn with_hero_gear(mut self, v: &Value) -> Overlay {
        for r in v["dps"].as_array().into_iter().flatten() {
            if let Some((&g, dps)) = ints(r).split_first() {
                self.hero_gear.insert(g as u32, dps.iter().map(|&d| d as i32).collect());
            }
        }
        for r in v["heal"].as_array().into_iter().flatten() {
            let Some((g, items)) = r.as_array().and_then(|a| a.split_first()) else { continue };
            let items = items.iter().map(ints).filter(|p| p.len() == 2).map(|p| (p[0] as u32, p[1] as i32)).collect();
            self.hero_gear_heal.insert(g.as_i64().unwrap_or(0) as u32, items);
        }
        self
    }

    /// Adds the raid's building weapon modes, given as `[[building gid, weapon data gid], ...]`.
    pub fn with_weapons(mut self, v: &Value) -> Overlay {
        for r in v.as_array().into_iter().flatten() {
            if let [g, w] = ints(r)[..] {
                self.weapons.insert(g as u32, w as u32);
            }
        }
        self
    }

    /// Adds what the replay document says of the avatars: the attacker's Town Hall and the home troop levels.
    pub fn with_avatars(mut self, replay: &Value) -> Overlay {
        let count = (0..).take_while(|i| self.bdata.contains_key(&(TOWN_HALL + i))).count() as i32;
        self.attacker_town_hall = replay["attacker"]["town_hall_lvl"].as_i64().map(|t| (t as i32, count));
        let levels = replay["defender"]["unit_upgrades"].as_array().into_iter().flatten();
        self.home_troops = levels.filter_map(|u| Some((u["id"].as_u64()? as u32, u["cnt"].as_i64()? as i32))).collect();
        self
    }

    /// Adds the raid's hero flags (`[[hero gid, x, y, w, h], ...]`).
    pub fn with_hero_flags(mut self, v: &Value) -> Overlay {
        // {"flags": rows, "town_hall_lvl": n}, or the bare rows
        self.home_town_hall = v["town_hall_lvl"].as_i64().map(|t| t as i32);
        let rows = if v.is_object() { &v["flags"] } else { v };
        for r in rows.as_array().into_iter().flatten() {
            let n = ints(r);
            if n.len() == 5 {
                self.hero_flags.insert(n[0] as u32, [n[1] as i32, n[2] as i32, n[3] as i32, n[4] as i32]);
            }
        }
        self
    }
}
