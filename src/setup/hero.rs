//! Defending heroes: each hero flag lays out its patrol points and spawns its hero at the defender's hero level.
use super::Setup;
use super::level::Lv;
use crate::bunker::start_leap;
use crate::char_ctor::{Born, w32, w64};
use crate::run::birth::{ability_list, path_lists};
use crate::mem::{ADDR_MASK, Mem, Ptr};
use crate::patrol_points::{Footprint, footprint_free, patrol_points};
use crate::troop_place::{Place, place_combat, place_troop};
use serde_json::Value;

const CHARACTER: u8 = 0;
const COMBAT: u8 = 12;
const HITPOINT: u8 = 13;
const MOVEMENT: u8 = 14;
/// modifier component type
const MODIFIER: u32 = 19;
const GID_BASE: u32 = 501_000_000;
/// hero state "ready"
const READY: i64 = 3;
const GOLD: i64 = 3_000_001;
/// Overlay column holding the patrol radius per hero level, in game distance units.
const DATA_PATROL: u64 = 0x10400;
const MOV_FOLLOW: u64 = 0x168;
const LEAP_MS: i32 = 3_600_000;
/// Index of the Town Hall data rows.
const TOWN_HALL: u32 = 14_000_000;
const TH_SCALE: u64 = 0x14c;

/// `{"id": gid, "cnt": n}` list lookup.
fn count(list: &Value, gid: u32) -> Option<i64> {
    list.as_array()?.iter().find(|e| e["id"].as_u64() == Some(gid as u64)).and_then(|e| e["cnt"].as_i64())
}

/// (hero data id, level) of every hero flag in the active layout whose hero is ready, in base order.
pub fn flag_heroes(replay: &Value) -> Vec<(u32, i32)> {
    let key = format!("m_defendingHero_{}", super::level::layouts(&replay["level"])[0]);
    let defender = &replay["defender"];
    replay["level"]["heroFlags"].as_array().into_iter().flatten()
        .map(|f| f[&key].as_u64().unwrap_or(0) as u32)
        .filter(|&gid| gid != 0 && count(&defender["hero_states"], gid) == Some(READY))
        .map(|gid| (gid, count(&defender["hero_upgrade"], gid).unwrap_or(0) as i32))
        .collect()
}

pub fn spawn_heroes(s: &mut Setup, lv: &Lv, replay: &Value) {
    let gold = count(&replay["attacker"]["resources"], GOLD as u32).unwrap_or(0) as i32;
    let th = replay["defender"]["town_hall_lvl"].as_u64().unwrap_or(0) as u32;
    let th_pct = s.overlay.bdata.get(&(TOWN_HALL + th)).and_then(|r| r.get(&TH_SCALE)).map(|&v| v as i32);
    for (gid, lvl) in flag_heroes(replay) {
        spawn(s, lv, gid, lvl, gold, th_pct);
    }
}

/// The waypoint a hero starts at, chosen from the attacker's gold and the hero's id.
pub fn start_index(gold: i32, gid: u32, n: i32) -> usize {
    if n == 0 {
        return 0;
    }
    ((gold.wrapping_add((gid as i32).wrapping_mul(10)) & 0x7fff_ffff) % n) as usize
}

fn spawn(s: &mut Setup, lv: &Lv, gid: u32, lvl: i32, gold: i32, th_pct: Option<i32>) {
    let Some(data) = s.def(gid) else {
        *s.stops.entry(format!("hero {gid}: no data head")).or_default() += 1;
        return;
    };
    let Some(&[fx, fy, fw, fh]) = s.overlay.hero_flags.get(&gid) else {
        *s.stops.entry(format!("hero {gid}: no flag footprint")).or_default() += 1;
        return;
    };
    let next = s.img.objs.get(&lv.mgr).map_or(0, |o| u32::from_le_bytes(o.bytes[0x5c..0x60].try_into().unwrap()));
    let Some(ch) = s.make(s.alloc.object(CHARACTER, GID_BASE + next), CHARACTER) else {
        *s.stops.entry("hero: no allocator answer".into()).or_default() += 1;
        return;
    };
    let child = |s: &mut Setup, off: u64, pool: u8| {
        let at = s.alloc.child(ch, off, pool);
        s.make(at, pool).unwrap_or(0)
    };
    let (combat, hp, mov) = (child(s, 0x40, COMBAT), child(s, 0x48, HITPOINT), child(s, 0x58, MOVEMENT));
    let fixed = s.statics.slots(&s.img, s.overlay, gid, combat, mov);
    if !fixed.is_empty() {
        // These hitpoint fields are null for heroes.
        s.alloc.fix(fixed.into_iter().chain([(hp + 0x48, 0), (hp + 0x50, 0)]).collect());
    }
    let heap10 = s.alloc.heap(ch + 0x10).unwrap_or(0) & ADDR_MASK;
    let b = Born { ch, combat, hp, mov, heap10, delta: s.statics.delta(), dump: s.alloc.words() };
    let blds: Vec<Ptr> = s.img.objs.iter().filter(|(_, o)| o.pool == super::building::BUILDING).map(|(a, _)| *a).collect();
    let fp = Footprint { x: fx << 9, y: fy << 9, w: fw, h: fh };
    let mut order = Vec::new();
    let ok = s.stage("hero spawn", |c| {
        let radius = c.level_word(data, DATA_PATROL, lvl, "HeroData +0x548 PatrolRadius")? as i32;
        let points = patrol_points(&mut |sx, sy| footprint_free(c, &blds, sx, sy, false), radius, fp)?;
        let (x, y) = points.get(start_index(gold, gid, points.len() as i32)).copied().unwrap_or((0, 0));
        w64(c, mov + MOV_FOLLOW, b.addr(mov + MOV_FOLLOW)?)?;
        let p = Place { data, level: lv.level, lvl, x, y, team: 1, release: true, th_pct };
        place_troop(c, &b, &p, lv.mgr, &[], &mut order)?;
        // The attacker side reserves item slots at construction, while a defender's are left empty.
        let slots = c.def_word(data, 0x408, "CharacterData +0x408 ItemSlotCount")? as i32;
        if slots > 0 {
            for off in [0x200, 0x210] {
                w64(c, ch + off, b.addr(ch + off)?)?;
                w32(c, ch + off + 8, slots)?;
            }
        }
        let r = c.def_word(data, 0x438, "HeroData +0x438")? as i32;
        w32(c, combat + 0x90, (if r < 0 { r + 0x1ff } else { r }) >> 9)
    });
    if !ok {
        return;
    }
    path_lists(&mut s.img, mov);
    // the modifier's list is the AbilityList record the later stages read
    let mask = s.img.objs.get(&ch).map_or(0, |o| u32::from_le_bytes(o.bytes[0x34..0x38].try_into().unwrap()));
    if mask >> MODIFIER & 1 != 0 {
        let modifier = b.addr(ch + 0x38 + 8 * MODIFIER as u64).unwrap_or(0);
        s.img.synth.insert(ch | 5, ability_list(modifier, &order));
    }
    // setLevel's combat_init precedes the spawn's tail
    s.stage("hero combat_init", |c| place_combat(c, &b));
    // globals +0xe1: defending characters start with a jump
    s.stage("hero jump", |c| if c.global_u8(0xe1)? != 0 { start_leap(c, ch, LEAP_MS) } else { Ok(()) });
}
