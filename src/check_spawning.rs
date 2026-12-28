//! Child spawning from a parent character: which troop and level, how many, where they appear, whether they leap or
//! wait, and what they inherit. Used by death spawns and timed troop summons.
use super::char_ctor::{cdata, clevel, w32};
use super::idle_walk::logic_rand;
use super::mem::{Ptr, R, missing};
use super::mover::MoveCalls;
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::ability::immunity_check;
use super::spell_summon::spawn_window;
use super::target_tests::is_hero;
use super::trap_tick::snap_passable;
use super::vt;
use crate::client_trig::sin1024;

/// The request for one batch of children. A `troop` of 0 means the parent's own troop, and a team of -1 means the
/// parent's.
#[derive(Clone, Copy, Debug)]
pub struct Args {
    pub troop: Option<(Ptr, u32)>,
    pub count: i32,
    pub level: i32,
    pub x: i32,
    pub y: i32,
    pub pattern: i32,
    pub r: i32,
    pub team: i32,
    pub given: Option<Given>,
    pub avatar: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Given {
    pub data: Ptr,
    /// its GlobalID: a served row's pointer may not be the client's (death.rs matches the birth by it)
    pub gid: u32,
    pub lvl: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Kid {
    pub data: Ptr,
    pub gid: u32,
    pub lvl: i32,
    pub team: i32,
    pub at: (i32, i32),
    pub leap: Option<((i32, i32), i32)>,
    pub wait: Option<i32>,
    /// the summon list entry +0x158[+0x164] the child takes (run/summon_list.rs)
    pub listed: Option<i32>,
    /// Defenders and jumpers hold position after their leap and then pick a target.
    pub hold: bool,
    pub given: Option<Given>,
    /// `lvl` is a placeholder for the attacker's own level of this troop.
    pub avatar: bool,
    /// the parent's lifetime (+0x18f set, +0x1d0), copied after the given ability with mov +0x1a2 = 0
    pub life: Option<i32>,
    /// The parent's master and leash, when summons inherit them.
    pub master: Option<(Ptr, i32)>,
    /// An evolved child keeps its parent's heading.
    pub face: Option<i32>,
    /// the caller's tail on the child checkSpawning returns (split.rs `inherit_apply`)
    pub inherit: Option<super::split::Inherit>,
    /// The parent's and a merge partner's sources of inherited abilities.
    pub abilities_from: [Option<Ptr>; 2],
    /// Set for troops spawned by a building, in milliseconds of shield. They do not register with a parent.
    pub crew: Option<i32>,
}

/// C's `(v · sin) >> 10` rounded toward zero.
pub fn sin_scaled(deg: i32, v: i32) -> i32 {
    (sin1024(deg.rem_euclid(360) as u32) * v as i64 / 1024) as i32
}

/// Spreads `n` children evenly around the circle, rotated by the parent's object id.
pub(super) fn angle(i: i32, n: i32, gid: i32) -> i32 {
    let base = gid.wrapping_mul(0x3b) % 0x168;
    if n > 0 { i * 0x168 / n + base } else { base }
}

/// The spawn pattern's angle for child `i` of `n`. `h` is the parent's heading and `a` the evenly spread angle.
pub fn pattern_angle(p: i32, i: i32, n: i32, h: i32, a: i32) -> i32 {
    if n <= 0 {
        return a;
    }
    match p & !1 {
        2 => {
            let half = if n == 1 { 1 } else { n >> 1 };
            let v = (half - (i / 2)) * 100 / half * 0x5a / 100;
            let side = if i & 1 == 0 { v } else { -v };
            side + if p == 2 { h + 0xb4 } else { h }
        }
        _ if p == 1 => {
            let step = 36000 / (n * 100);
            (h + step + step * i + 0xb4) % 0x168
        }
        8 => {
            let base = if p == 9 { 0x5a } else { 0 } + h;
            if i * 2 - n + 1 >= 0 { base } else { base + 0xb4 }
        }
        6 => {
            let base = if p == 7 { 0xb4 } else { 0 } + h;
            if n - 1 == 0 { base } else { base + i * 0x5a / (n - 1) - 0x2d }
        }
        4 => {
            let step = 36000 / (n * 100);
            (if p == 5 { 0xb4 } else { 0 }) + h + (step + step * i) % 0x1e
        }
        _ => a,
    }
}

/// The spawn ring radius for child `i` of `n`. Line patterns spread the children by their distance from the middle.
pub fn pattern_ring(p: i32, i: i32, n: i32, r: i32) -> i32 {
    if p & !1 != 8 || n <= 0 {
        return r;
    }
    let k = i * 2 - n;
    let m = if k + 1 >= 0 { k + 1 } else { !k };
    m.wrapping_mul(r) / 2
}

/// Spawns the children of `ch`. The secondary troop and level summon troop are passed as (data, object id) when set.
pub fn check_spawning(c: &mut impl MoveCalls, ch: Ptr, a: &Args, secondary: Option<(Ptr, u32)>,
                      summon: Option<(Ptr, u32)>) -> R<Vec<Kid>> {
    let pdata = c.ptr(ch, 0x18, "char+0x18 data")?;
    let plvl = c.i32(ch, 0x140, "char+0x140 level")?;
    let mut pattern = a.pattern;
    let (kd, kgid) = match a.troop {
        Some(t) => t,
        None => match secondary {
            Some(t) => {
                if cdata(c, pdata, 0x120, "CharacterData+0x120 SecondaryTroopPattern")? != 0 {
                    return missing("unsupported SecondaryTroopPattern (enum not available)");
                }
                pattern = 0;
                t
            }
            None => match summon {
                Some(t) => t,
                None => return Ok(Vec::new()),
            },
        },
    };
    let hero = is_hero(c, ch)?;
    let combat = combat_getter(c, ch)?;
    let ld = if combat == 0 { 0 } else { c.ptr(combat, 0x18, "combat+0x18 data")? };
    let merge = cdata(c, pdata, 0x428, "CharacterData+0x428 MergeToCharacter")? != 0;
    if cdata(c, kd, 0x125, "CharacterData+0x125 IsSecondaryTroop")? == 0 && !hero && !merge {
        return Ok(Vec::new());
    }
    let top = cdata(c, kd, 0xc8, "CharacterData+0xc8 level count")? as i32;
    let mut klvl = if top <= plvl { top - 1 } else { plvl };
    if summon.is_some_and(|s| s.0 == kd) {
        klvl = c.i32(ld, 0x198, "data+0x198 SummonLevel")?;
    }
    let n = if hero || merge {
        klvl = a.level;
        a.count
    } else {
        let cnt = clevel(c, pdata, 0x170, plvl, "CharacterData+0x170 SecondaryTroopCnt")? as i32;
        let damaged = cdata(c, pdata, 0x3a0, "CharacterData+0x3a0 SpawnWhenDamaged")? >= 1
            && cdata(c, pdata, 0x3a4, "CharacterData+0x3a4")? >= 1;
        match (cnt, a.count) {
            // l.123-128: the caller's count, else what the damage spawns (hp +0x104) left of SecondaryTroopCnt
            (_, k) if damaged && k > 0 => k,
            _ if damaged => {
                let hp = hitpoint_getter(c, ch)?;
                cnt.wrapping_sub(c.i32(hp, 0x104, "hp+0x104 spawned")?)
            }
            (0, 0) => {
                let k = c.i32(ld, 0x178, "data+0x178 SummonTroopCount")?;
                let limit = c.i32(ld, 0x184, "data+0x184 SummonLimit")?;
                let live = c.i32(ch, 0x164, "char+0x164 live summons")?;
                if live + k <= limit { k } else { limit - live }
            }
            (0, k) => k,
            (k, _) => k,
        }
    };
    if n < 1 {
        return Ok(Vec::new());
    }
    let hp = hitpoint_getter(c, ch)?;
    let team = if a.team < 0 { c.i32(hp, 0x14, "hp+0x14 team")? } else { a.team };
    let hold = team == 1 || cdata(c, kd, 0x232, "CharacterData+0x232 IsJumper")? != 0;
    let master = if ld != 0 && c.u8(ld, 0x24b, "data+0x24b SummonsInheritMaster")? != 0 {
        let m = c.ptr(combat, 0x498, "combat+0x498 master")?;
        if m == 0 { None } else { Some((m, c.i32(combat, 0x32c, "combat+0x32c leash")?)) }
    } else {
        None
    };
    let life = if c.u8(ch, 0x18f, "char+0x18f lifetime")? != 0 {
        Some(c.i32(ch, 0x1d0, "char+0x1d0 lifetime")?)
    } else {
        None
    };
    let abilities_from = [super::ability_inherit::inherits_from(c, ch, kd)?, None];
    let pgid = c.i32(ch, 0x30, "char+0x30 gid")?;
    let random = cdata(c, pdata, 0x291, "CharacterData+0x291 RandomizeSecSpawnDist")? != 0;
    let heading = if pattern == 0 { 0 } else { heading(c, ch)? };
    let flying = cdata(c, kd, 0x230, "CharacterData+0x230 IsFlying")? != 0;
    let still = cdata(c, kd, 0x220, "CharacterData+0x220 Speed")? == 0;
    let summoner = ld != 0 && c.ptr(ld, 0x170, "data+0x170 SummonTroop")? != 0;
    let alive = c.i32(hp, 0x20, "hp+0x20")? > 0;
    let delay = if ld == 0 { 0 } else { c.i32(ld, 0x19c, "AttackerItemData+0x19c SummonDelay")? };
    let base_r = if hero { 0x300 } else { cdata(c, pdata, 0x12c, "CharacterData+0x12c SecondarySpawnDist")? as i32 };
    let r = if a.r != -1 { a.r } else if vt::data_type(c, kd)? == 0x1b { 0x600 } else { base_r };
    let push = (cdata(c, kd, 0x280, "CharacterData+0x280 PushbackSpeed")? as i32).max(1);
    let mut seed = pgid as u32;
    let mut out = Vec::new();
    for i in 0..n {
        let mut ang = angle(i, n, pgid);
        if hero {
            let k = ((i + c.i32(ch, 0x178, "char+0x178 hero summons")? + 1) % 0xc).max(1);
            ang = pgid.wrapping_mul(0x3b) % 0x168 + 0x168 / k;
        }
        let ang = pattern_angle(pattern, i, n, heading, ang);
        let at = if flying {
            let off = pattern_ring(pattern, i, n, cdata(c, pdata, 0x130, "CharacterData+0x130 SecondarySpawnOffset")? as i32);
            (a.x + sin_scaled(ang + 90, off), a.y + sin_scaled(ang, off))
        } else if still {
            (a.x, a.y)
        } else {
            let level = c.ptr(ch, 8, "char+0x8 level")?;
            let window = spawn_window(c, level)?;
            // A child with no passable spot nearby is skipped.
            let Some(s) = snap_passable(c, a.x, a.y, window)? else { continue };
            s
        };
        let mut listed = None;
        if summoner || hero {
            let live = c.i32(ch, 0x164, "char+0x164 live summons")?;
            listed = Some(live);
            let cap = c.i32(ch, 0x160, "char+0x160 summon list capacity")?;
            let grown = if live * 2 == 0 { 5 } else { live * 2 };
            if live == cap && live < grown {
                w32(c, ch + 0x160, grown)?;
            }
            w32(c, ch + 0x164, live + 1)?;
        }
        let mut wait = None;
        let leap = (r > 0).then(|| {
            let r = if random { logic_rand(&mut seed, r) + (r as u32 >> 1) as i32 } else { r };
            let t = if 3 * push != 0 { 2 * r / (3 * push) } else { 0 };
            ((sin_scaled(ang + 90, r), sin_scaled(ang, r)), t)
        });
        if let Some((_, t)) = leap.filter(|_| alive) {
            if summoner {
                wait = Some(t);
            } else if hero {
                wait = Some(1 + 100 * i);
            }
        }
        if delay != 0 {
            wait = Some(delay);
        }
        if hero {
            let k = c.i32(ch, 0x178, "char+0x178 hero summons")?;
            w32(c, ch + 0x178, k + 1)?;
        }
        out.push(Kid { data: kd, gid: kgid, lvl: klvl, team, at, leap, wait, listed, hold, given: a.given,
                       avatar: a.avatar && (hero || merge), life, master, face: None, inherit: None, abilities_from, crew: None });
    }
    Ok(out)
}

/// The parent's heading. Facing the master's target (ability 0x3d) is not implemented.
fn heading(c: &mut impl MoveCalls, ch: Ptr) -> R<i32> {
    let mods = modifier_lookup(c, ch)?;
    if mods != 0 && immunity_check(c, mods, 0x3d)? {
        return missing("unsupported heading toward the master (ability=0x3d)");
    }
    let mov = movement_getter(c, ch)?;
    if mov == 0 { Ok(0) } else { c.i32(mov, 0x6c, "mov+0x6c heading") }
}

/// A timed summon. The children that join the owner's list are added to its summon count.
pub fn summon_troop(c: &mut impl MoveCalls, combat: Ptr, owner: Ptr, secondary: Option<(Ptr, u32)>,
                    summon: Option<(Ptr, u32)>, pattern: i32) -> R<Vec<Kid>> {
    let before = c.i32(owner, 0x164, "char+0x164 live summons")?;
    let a = Args { troop: None, count: 0, level: 0, x: vt::x(c, owner)?, y: vt::y(c, owner)?, pattern, r: -1, team: -1,
                   given: None, avatar: false };
    let kids = check_spawning(c, owner, &a, secondary, summon)?;
    let after = c.i32(owner, 0x164, "char+0x164 live summons")?;
    let n = c.i32(combat, 0x19c, "combat+0x19c summons")?;
    w32(c, combat + 0x19c, after - before + n)?;
    Ok(kids)
}
