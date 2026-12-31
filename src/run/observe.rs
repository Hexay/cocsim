//! What can be seen of a running battle, as JSON rows named by `FIELDS`. Positions are in 1/512 tile, hitpoints
//! x100 as the game keeps them, levels are indexes, team 0 attacks.
use super::battle::{Battle, result};
use super::battle_over::game_mode;
use super::cmd::HERO;
use super::recall::waiting;
use super::tally::data_gid;
use crate::image::{Image, Obj};
use crate::mem::{ADDR_MASK, Ptr};
use crate::memory::Memory;
use crate::target_tests::cloaked;
use serde_json::{Value, json};

/// (list, its columns)
pub const FIELDS: [(&str, &[&str]); 6] = [
    ("buildings", &["id", "data", "level", "x", "y", "hp", "max_hp", "aim", "attacks", "invisible"]),
    ("units", &["id", "data", "level", "x", "y", "hp", "max_hp", "team", "target", "attacks", "waiting", "recalled",
                "invisible"]),
    ("recalled", &["list", "castle", "unit"]),
    ("spells", &["id", "data", "level", "x", "y", "team"]),
    ("traps", &["id", "data", "level", "x", "y"]),
    ("shots", &["id", "data", "x", "y", "from_x", "from_y", "aim_x", "aim_y", "air"]),
];

const CHARACTER: u8 = 0;
const PROJECTILE: u8 = 1;
const TRAP: u8 = 2;
const BUILDING: u8 = 3;
const SPELL: u8 = 35;
/// building +0x167: a Hidden Tesla that has not come up (reveal.rs)
const HIDDEN: usize = 0x167;
/// building +0x15c: where its turret points, in 1/1000 degree from +x towards +y
const AIM: usize = 0x15c;
/// char +0x14c: a squad member whose spawn delay still runs; it is not on the map yet (clocks.rs)
const HELD: usize = 0x14c;
/// char +0x194: taken off the map by a recall or its master's dash, until +0x195 (recall_redeploy.rs)
const RECALLED: usize = 0x194;

fn int(o: &Obj, at: usize) -> i32 {
    o.bytes.get(at..at + 4).map_or(0, |b| i32::from_le_bytes(b.try_into().unwrap()))
}

fn flag(o: &Obj, at: usize) -> bool {
    o.bytes.get(at).is_some_and(|b| *b != 0)
}

fn held<'a>(img: &'a Image, o: &Obj, at: usize) -> Option<&'a Obj> {
    let p = o.bytes.get(at..at + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()) & ADDR_MASK)?;
    img.objs.get(&p)
}

/// id, data, level index, x, y; `level`: where the object keeps its level.
fn head(img: &Image, a: Ptr, o: &Obj, level: usize) -> Vec<i64> {
    vec![int(o, 0x30) as i64, data_gid(img, a) as i64, int(o, level) as i64, int(o, 0x20) as i64, int(o, 0x24) as i64]
}

/// Current and maximum hitpoints and the team.
fn health(img: &Image, o: &Obj) -> Option<[i64; 3]> {
    held(img, o, 0x48).map(|h| [int(h, 0x20) as i64, int(h, 0x1c) as i64, int(h, 0x14) as i64])
}

/// How often it has attacked.
fn attacks(img: &Image, o: &Obj) -> i64 {
    held(img, o, 0x40).map_or(0, |combat| int(combat, 0x110) as i64)
}

fn building(img: &Image, a: Ptr, o: &Obj) -> Option<Vec<i64>> {
    let mut row = head(img, a, o, 0x158);
    row.extend(&health(img, o)?[..2]);
    row.extend([int(o, AIM) as i64 / 1000, attacks(img, o)]);
    Some(row)
}

fn unit(img: &Image, a: Ptr, o: &Obj) -> Option<Vec<i64>> {
    let mut row = head(img, a, o, 0x140);
    row.extend(health(img, o)?);
    row.push(held(img, o, 0x40).and_then(|c| held(img, c, 0x28)).map_or(0, |t| int(t, 0x30) as i64));
    row.extend([attacks(img, o), flag(o, HELD) as i64, (flag(o, RECALLED) && !flag(o, RECALLED + 1)) as i64]);
    Some(row)
}

fn spell(img: &Image, a: Ptr, o: &Obj) -> Option<Vec<i64>> {
    let mut row = head(img, a, o, 0x130);
    row.push(int(o, 0x150) as i64);
    (!flag(o, 0x15e)).then_some(row)
}

fn triggered(img: &Image, o: &Obj) -> bool {
    held(img, o, 0x78).is_some_and(|t| flag(t, 0x28))
}

impl Battle {
    /// The battle as the attacker sees it. `reveal_all` adds what the game hides: traps before they trigger, Hidden
    /// Teslas before they come up and the defending Clan Castle's troops.
    pub fn observe(&self, reveal_all: bool) -> Value {
        let img = &self.img;
        let rows = |pool, row: &dyn Fn(Ptr, &Obj) -> Option<Vec<i64>>| self.rows(pool, row);
        let mut out = result(img);
        out["sub"] = json!(self.now());
        out["over"] = json!(self.ended().map(|e| e.1.name()));
        out["time_left"] = json!(self.time_left());
        out["buildings"] = json!(rows(BUILDING, &|a, o| {
            if reveal_all || !flag(o, HIDDEN) { self.with_cloak(a, building(img, a, o)?) } else { None }
        }));
        out["traps"] = json!(rows(TRAP, &|a, o| (reveal_all || triggered(img, o)).then(|| head(img, a, o, 0x140))));
        out["units"] = json!(rows(CHARACTER, &|a, o| self.with_cloak(a, unit(img, a, o)?)));
        out["spells"] = json!(rows(SPELL, &|a, o| spell(img, a, o)));
        out["shots"] = self.shots();
        out["recalled"] = json!(waiting(img).into_iter().flat_map(|(list, side, chars)| {
            chars.into_iter().filter_map(move |ch| Some([i64::from(list), i64::from(side), int(img.objs.get(&ch)?, 0x30) as i64]))
        }).collect::<Vec<_>>());
        out["army"] = self.army.to_json();
        out["abilities"] = json!(self.ready_heroes());
        if reveal_all {
            out["hidden"] = json!(rows(BUILDING, &|_, o| flag(o, HIDDEN).then(|| vec![int(o, 0x30) as i64])).concat());
            out["clan_castle"] = json!(self.cmds.cc);
        }
        out
    }

    fn rows(&self, pool: u8, row: &dyn Fn(Ptr, &Obj) -> Option<Vec<i64>>) -> Vec<Vec<i64>> {
        self.img.objs.of_pool(pool).filter_map(|(a, o)| row(*a, o)).collect()
    }

    /// Only the projectiles, which can come and go between two looks at the whole battle.
    pub fn shots(&self) -> Value {
        json!(self.rows(PROJECTILE, &|a, o| {
            let place = |off| [int(o, off) as i64, int(o, off + 4) as i64];
            let ([x, y], [from_x, from_y], [aim_x, aim_y]) = (place(0x20), place(0x224), place(0x170));
            let air = (int(o, 0x1e8) == 0) as i64;
            Some(vec![int(o, 0x30) as i64, data_gid(&self.img, a) as i64, x, y, from_x, from_y, aim_x >> 3, aim_y >> 3, air])
        }))
    }

    /// The row of `obj` and whether a spell or an ability makes it invisible.
    fn with_cloak(&self, obj: Ptr, mut row: Vec<i64>) -> Option<Vec<i64>> {
        row.push(cloaked(&mut Memory::new(&self.img, &self.overlay, None), obj).unwrap_or(false) as i64);
        Some(row)
    }

    /// Sub-steps until time runs out; None before the first deploy starts the clock.
    fn time_left(&self) -> Option<i64> {
        self.army_moved().then_some(())?;
        let timer = held(&self.img, &self.img.objs[&game_mode(&self.img)?], 0x50)?;
        Some(int(timer, 0) as i64 - int(timer, 8) as i64 - self.now() as i64)
    }

    fn army_moved(&self) -> bool {
        self.tally.ticks.contains_key("battle timer: started")
    }

    /// The deployed heroes whose ability can be used now.
    fn ready_heroes(&self) -> Vec<u32> {
        let mut heroes: Vec<u32> = self.img.objs.of_pool(CHARACTER).map(|(a, _)| data_gid(&self.img, *a))
            .filter(|g| g / 1_000_000 == HERO).collect();
        heroes.sort_unstable();
        heroes.dedup();
        heroes.retain(|&h| self.ability_ready(h));
        heroes
    }
}
