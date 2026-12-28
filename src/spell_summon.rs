//! The summon pulse of a spell: chooses each child's spot, level, spawn delay and leap. The caller creates the child.
use super::mem::{Ptr, R, missing};
use super::mover::MoveCalls;
use super::idle_walk::logic_rand;
use super::trap_tick::snap_passable;
use super::troop_place::Place;
use crate::client_trig::sin1024;
use std::collections::HashMap;

/// SpellData pseudo columns per level: the row count, then per row r at +0x10 + 0x10·r the CharacterData gid, unit
/// count (+0x310), level index (+0x320), spread ms (+0x330) and first group (+0x340, at +0x100 + 4·r).
pub const SUMMON: u64 = 0x10800;
const LEVEL: u64 = 0x130;
const RADIUS: u64 = 0x170;
/// SpellData UseNoSpawnDelay / UseNoPushbackSpawnDelay
const NO_SPAWN_DELAY: u64 = 0x460;
const NO_PUSHBACK_DELAY: u64 = 0x461;
/// CharacterData: level count, SecondarySpawnOffset (·512/100), IsFlying, PushbackSpeed, IsJumper
const C_LEVELS: u64 = 0xc8;
const C_OFFSET: u64 = 0x130;
const C_FLYING: u64 = 0x230;
const C_PUSH_SPEED: u64 = 0x280;
pub const C_JUMPER: u64 = 0x232;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Troops,
    Carried,
    Clone,
}

/// A summon pulse the spell tick queued: the spell and the pulse's centre (spell + the tick's offset).
#[derive(Clone, Copy, Debug)]
pub struct Summon {
    pub spell: Ptr,
    pub x: i32,
    pub y: i32,
    pub kind: Kind,
}

/// One child: data, level index, spot, delay and leap (offset and time).
#[derive(Clone, Copy, Debug)]
pub struct Child {
    pub data: Ptr,
    pub gid: u32,
    pub lvl: i32,
    pub at: (i32, i32),
    pub delay: i32,
    pub leap: (i32, i32),
    pub leap_ms: i32,
}

/// Children are released without a deploy.
pub fn child_place(k: &Child, level: Ptr, team: i32) -> Place {
    Place { data: k.data, level, lvl: k.lvl, x: k.at.0, y: k.at.1, team, release: true, th_pct: None }
}

/// C's `(v · sin) >> 10` rounded toward zero.
fn sin_scaled(deg: i32, v: i32) -> i32 {
    (sin1024(deg.rem_euclid(360) as u32) * v as i64 / 1024) as i32
}

/// Snap window for spawns. The capital flag is read as unset, so `MAX_SPAWN_DISTANCE` applies in war.
pub fn spawn_window(c: &mut impl MoveCalls, level: Ptr) -> R<i32> {
    let capital = c.ptr(level, 0x608, "level+0x608").unwrap_or(0) != 0;
    c.global_i32(if capital { 0x65c } else { 0x658 })
}

/// The children of pulse `p`; `datas`: CharacterData address by gid (the image's heads).
pub fn children(c: &mut impl MoveCalls, p: Summon, datas: &HashMap<u32, Ptr>) -> R<Vec<Child>> {
    let s = p.spell;
    let d = c.ptr(s, 0x18, "spell+0x18 data")?;
    let sl = c.i32(s, LEVEL, "spell+0x130 level")?;
    let rows = c.level_word(d, SUMMON, sl, "SpellData SummonTroop rows")? as usize;
    let no_push = c.def_word(d, NO_PUSHBACK_DELAY, "SpellData+0x461 UseNoPushbackSpawnDelay")? != 0;
    let mut out = Vec::new();
    for r in 0..rows {
        let at = SUMMON + 0x10 + 0x10 * r as u64;
        let gid = c.level_word(d, at, sl, "SpellData SummonTroop gid")? as u32;
        let n = c.level_word(d, at + 4, sl, "SpellData+0x310 units")? as i32;
        let want = c.level_word(d, at + 8, sl, "SpellData+0x320 troop level")? as i32;
        let spread = c.level_word(d, at + 0xc, sl, "SpellData+0x330 spread")? as i32;
        let first = c.level_word(d, SUMMON + 0x100 + 4 * r as u64, sl, "SpellData+0x340 first group")? as i32;
        let Some(&cd) = datas.get(&gid) else { return missing(format!("summon CharacterData {gid} (no head)")) };
        let top = c.def_word(cd, C_LEVELS, "CharacterData+0xc8 level count")? as i32 - 1;
        let lvl = if want < 1 { 0 } else { want.min(top) };
        let groups = (n - first).max(1);
        let mut acc = -(spread * first);
        let mut a = p.y + p.x * 7;
        for k in 0..n.max(0) {
            acc += spread;
            let spot = if c.def_word(cd, C_FLYING, "CharacterData+0x230 IsFlying")? == 0 {
                let level = c.ptr(s, 8, "spell+0x8 level")?;
                let window = spawn_window(c, level)?;
                let (sx, sy) = (c.i32(s, 0x20, "spell+0x20 x")?, c.i32(s, 0x24, "spell+0x24 y")?);
                snap_passable(c, sx, sy, window)?
            } else {
                let off = c.def_word(cd, C_OFFSET, "CharacterData+0x130 SecondarySpawnOffset")? as i32;
                Some((p.x + sin_scaled(a + 90, off), p.y + sin_scaled(a, off)))
            };
            if let Some(spot) = spot {
                let mut seed = (7 * k).wrapping_add(c.i32(s, 0x30, "spell+0x30 gid")?) as u32;
                let mut big = c.i32(s, 0x134, "spell+0x134 radius")?;
                if big < 1 {
                    big = c.level_word(d, RADIUS, sl, "SpellData+0x170 Radius")? as i32;
                }
                let rr = big / 3 + logic_rand(&mut seed, (big << 1) / 3);
                let speed = (c.def_word(cd, C_PUSH_SPEED, "CharacterData+0x280 PushbackSpeed")? as i32).max(1);
                let leap_ms = (rr * 2) / (speed * 3);
                let base = acc / groups;
                let mut delay = if no_push { 0 } else { leap_ms } + base;
                if first > 0 {
                    let floor = if c.def_word(d, NO_SPAWN_DELAY, "SpellData+0x460 UseNoSpawnDelay")? != 0 { 0 } else { 200 };
                    delay = delay.max(floor);
                }
                out.push(Child { data: cd, gid, lvl, at: spot, delay, leap: (sin_scaled(a + 90, rr), sin_scaled(a, rr)), leap_ms });
            }
            a += 150;
        }
    }
    Ok(out)
}
