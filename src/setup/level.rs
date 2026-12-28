//! Creates the battle's single objects: game mode, level, battle log, battle timer and object manager.
use super::Setup;
use crate::mem::{Mem, Ptr, R};
use crate::char_ctor::{w32, w64, w8};
use serde_json::Value;

pub const GAME_MODE: u8 = 27;
pub const LEVEL: u8 = 28;
pub const BATTLE_LOG: u8 = 29;
pub const TIMER: u8 = 32;
pub const OBJ_MGR: u8 = 33;
/// pool for the visiting avatar and its variables list
pub const AVATAR: u8 = 45;

/// The singletons' addresses.
#[derive(Clone, Copy)]
pub struct Lv {
    pub gm: Ptr,
    pub level: Ptr,
    pub log: Ptr,
    pub timer: Ptr,
    pub mgr: Ptr,
}

/// Makes the singletons and links them: gm+0x18 level, gm+0x50 timer, level+0x40 battle log, level+0x58 gm,
/// level+0x68 (+8·village type 0) the object manager, mgr+0x90 level; gm+0x70 the battle seed S (the replay's
/// "timestamp", object-ids.md: LogicRandom(S + gid)).
pub fn make_level(s: &mut Setup, replay: &Value) -> Option<Lv> {
    let one = |s: &mut Setup, pool: u8| {
        let at = s.alloc.object(pool, 0);
        s.make(at, pool)
    };
    let lv = Lv { gm: one(s, GAME_MODE)?, level: one(s, LEVEL)?, log: one(s, BATTLE_LOG)?, timer: one(s, TIMER)?,
                  mgr: one(s, OBJ_MGR)? };
    let seed = replay["timestamp"].as_i64().unwrap_or(0) as i32;
    let kind = replay["level"]["matchType"].as_i64().unwrap_or(0) as i32;
    let avatars = [0x48, 0x50].map(|o| s.alloc.heap(lv.level + o).unwrap_or(0));
    s.stage("level load", |c| {
        w64(c, lv.level + 0x48, avatars[0])?;
        w64(c, lv.level + 0x50, avatars[1])?;
        w32(c, lv.level + 0x270, kind)?;
        w8(c, lv.level + 0x480, loads_state(kind) as u8)?;
        map_size(c, lv.level)
    });
    // Fields that start at -1.
    s.stage("ctor words", |c| {
        for o in [0x64, 0x6c, 0x70] {
            w32(c, lv.gm + o, -1)?;
        }
        for o in [0x200, 0x268, 0x2a8, 0x2cc, 0x2d4] {
            w32(c, lv.log + o, -1)?;
        }
        Ok(())
    });
    attacker_variables(s, avatars[1], &replay["attacker"]["variables"]);
    let end = replay["end_tick"].as_i64().unwrap_or(0) as i32;
    s.stage("loadReplay", |c| load_replay(c, &lv, end));
    let [home, war, night] = layouts(&replay["level"]);
    s.stage("level layouts", |c| {
        w32(c, lv.level + 0x3bc, home)?;
        w32(c, lv.level + 0x3c0, war)?;
        w32(c, lv.level + 0x3c4, night)
    });
    s.stage("level links", |c| {
        w64(c, lv.gm + 0x18, lv.level)?;
        w64(c, lv.gm + 0x50, lv.timer)?;
        w32(c, lv.gm + 0x70, seed)?;
        w64(c, lv.level + 0x40, lv.log)?;
        w64(c, lv.level + 0x58, lv.gm)?;
        w64(c, lv.level + 0x68, lv.mgr)?;
        w64(c, lv.mgr + 0x90, lv.level)
    });
    Some(lv)
}

/// The active, war and Builder Base layout indexes. A negative one counts as 0.
pub fn layouts(level: &Value) -> [i32; 3] {
    let word = |k: &str| level[k].as_i64().map(|v| v as i32);
    let home = word("active_layout").unwrap_or(0).max(0);
    let war_base = level["war_base"].as_bool() == Some(true);
    let war = word("war_layout").unwrap_or(if war_base { 1 } else { home }).max(0);
    [home, war, word("act_l2").unwrap_or(0).max(0)]
}

/// Fills the attacking avatar's variables from the replay's `attacker.variables`.
fn attacker_variables(s: &mut Setup, avatar: Ptr, vars: &Value) {
    let avatar = avatar & crate::mem::ADDR_MASK;
    let Some(vals) = vars.as_array().filter(|v| !v.is_empty() && avatar != 0) else { return };
    // the list and its data sit behind the avatar in one object: no allocator answer, so no later address moves
    let (list, data) = (avatar + 0x100, avatar + 0x110);
    if s.make(Some((avatar, 0x110 + 4 * vals.len())), AVATAR).is_none() {
        return;
    }
    s.stage("replay load variables", |c| {
        w64(c, avatar + 0xf8, list)?;
        w64(c, list, data)?;
        w32(c, list + 0xc, vals.len() as i32)?;
        for (i, v) in vals.iter().enumerate() {
            w32(c, data + 4 * i as u64, v.as_i64().unwrap_or(0) as i32)?;
        }
        Ok(())
    });
}

/// Sets the replay state, its end sub-step and the battle timer. Without the replay state no attack is seen as in
/// progress.
fn load_replay(c: &mut impl Mem, lv: &Lv, end: i32) -> R<()> {
    w32(c, lv.gm, 5)?;
    w32(c, lv.gm + 0x60, end)?;
    let secs = c.global_i32(0x1f4)? + c.global_i32(0x1fc)?;
    let now = c.i32(lv.level, 0x60, "level+0x60 sub-step")?;
    w32(c, lv.timer, now + ((secs as i64 * 1000) >> 4) as i32)?;
    w32(c, lv.timer + 4, -1)?;
    w32(c, lv.timer + 8, 0)
}

/// Whether battle type `t` (the replay's `matchType`) sets the level's load state flag.
fn loads_state(t: i32) -> bool {
    t == 2 || t & !1 == 8 || ((0..=13).contains(&t) && 0x3ca8 >> t & 1 != 0)
}

/// Sets the map size and playable area. War battles use 50 tiles. The other home village sizes are not supported.
fn map_size(c: &mut impl Mem, level: Ptr) -> R<()> {
    let village = c.i32(level, 0x490, "level+0x490 village")?;
    let (size, lo, hi) = if village == 1 { (0x5000, 3, 0x25) } else { (0x6400, 3, 0x2f) };
    w32(c, level + 0x18, size)?;
    w32(c, level + 0x1c, size)?;
    for (o, v) in [(0x20, lo), (0x24, lo), (0x28, hi), (0x2c, hi)] {
        w32(c, level + o, v)?;
    }
    Ok(())
}

/// Counts the buildings that make up destruction, leaving out walls.
pub fn count_buildings(c: &mut impl Mem, level: Ptr, blds: &[Ptr]) -> R<()> {
    let (mut standing, mut counted) = (0, 0);
    for &b in blds {
        let hp = crate::object::hitpoint_getter(c, b)?;
        let data = c.ptr(b, 0x18, "obj+0x18 data")?;
        if hp == 0 || c.def_word(data, crate::mem::DEF_CLASS_71, "BuildingClass+0x71 wall")? != 0 {
            continue;
        }
        standing += (c.i32(hp, 0x20, "hp+0x20 hp")? > 0) as i32;
        let left_out = c.u8(b, 0x166, "bld+0x166")? != 0 && c.ptr(b, 0x140, "bld+0x140")? == 0
            && c.i32(b, 0x1ac, "bld+0x1ac")? < 1;
        counted += !left_out as i32;
    }
    w32(c, level + 0x230, counted)?;
    w32(c, level + 0x234, standing)
}
