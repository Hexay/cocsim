//! Guardians: buildings that house one, such as a level 18 Town Hall, spawn it when the level loads. It starts
//! untargetable.
use super::Setup;
use super::building::BLD_LEVEL;
use super::level::Lv;
use crate::char_ctor::{Born, CHAR_LEVEL, w32, w64};
use crate::image::{Obj, RUN_HEAP};
use crate::guardian::{self as comp, LEN, Row, available, default_guardian, row};
use crate::run::birth::ability_list;
use crate::run::team::town_halls;
use crate::mem::{ADDR_MASK, Mem, Ptr, R, missing};
use crate::modifier_ctor::{AbilitySlot, MODIFIER};
use crate::patrol_points::{footprint, footprint_free, patrol_points};
use crate::troop_place::{GID_BASE, NEXT_ID, Place, place_combat, place_troop};
use crate::vt::{x, y};
use serde_json::Value;

pub(super) use crate::guardian::T_GUARDIAN;
const HOUSES: u64 = BLD_LEVEL + 0x128;
/// matchType values whose layout is the war one: (matchType | 2) == 7
const WAR_LAYOUT: i64 = 7;
const SLOT: u64 = 0x38 + 8 * T_GUARDIAN;
const CHARACTER: u8 = 0;
const COMBAT: u8 = 12;
const HITPOINT: u8 = 13;
const MOVEMENT: u8 = 14;
const ABILITY: u8 = 38;
/// combat +0x278 of a guardian inside its building
const INSIDE: i32 = 0x1518;
/// slots of the modifier's own block that answer for its abilities' addresses
const ABILITIES: u64 = 0x800;

pub(super) fn houses(c: &mut impl Mem, data: Ptr, lvl: i32) -> R<bool> {
    Ok(c.level_word(data, HOUSES, lvl, "BuildingData +0x128 HousesGuardians")? != 0)
}

/// A war uses the war layout and other home village battles use the active one.
pub fn layout(level: &Value) -> i32 {
    let [home, war, _] = super::level::layouts(level);
    if level["matchType"].as_i64().unwrap_or(0) | 2 == WAR_LAYOUT { war } else { home }
}

/// The level of guardian `gid`. A Town Hall base holds every guardian, unlisted ones at level index 0. None when it is
/// absent or upgrading, so it does not spawn.
pub fn manager_level(level: &Value, gid: u32, town_hall: bool) -> Option<i32> {
    let entries = level["guardian_manager"]["m_pGuardians"].as_array();
    let entry = entries.into_iter().flatten().take(0x400).find(|e| e["m_pGuardian"].as_i64() == Some(gid as i64));
    match entry {
        Some(e) if e["upg_t"].is_number() => None,
        Some(e) => Some(e["m_pGuardianUpgradeLevel"].as_i64().unwrap_or(0) as i32),
        None => town_hall.then_some(0),
    }
}

/// Spawns the guardian of every building that houses one, in base order.
pub(super) fn load_guardians(s: &mut Setup, lv: &Lv, replay: &Value) {
    let level = &replay["level"];
    let town_hall = !town_halls(&s.img).is_empty();
    for b in super::buildings(s) {
        let (mut at, mut id) = (0, 0);
        s.stage("guardian load", |c| {
            at = c.ptr(b, SLOT, "bld guardian slot")?;
            id = c.i32(b, 0x30, "obj+0x30 gid")?;
            Ok(())
        });
        if at == 0 {
            continue;
        }
        let n = layout(level);
        let own = level["buildings"].as_array().into_iter().flatten().find(|j| j["id"].as_i64() == Some(id as i64));
        let picked = own.and_then(|j| j[format!("m_currentGuardians_{n}")].as_u64()).map(|g| g as u32);
        let Some(gid) = picked.filter(|&g| available(s.overlay, g)).or_else(|| default_guardian(s.overlay)) else {
            s.stage("guardian load", |_| missing::<()>("GuardianData rows: no default"));
            continue;
        };
        let mut block = vec![0u8; LEN];
        block[comp::OWNER as usize..][..8].copy_from_slice(&b.to_le_bytes());
        block[comp::CLOCK as usize..][..4].copy_from_slice(&(-1i32).to_le_bytes());
        block[comp::GID as usize..][..4].copy_from_slice(&gid.to_le_bytes());
        s.img.objs.insert(at, Obj { pool: RUN_HEAP, bytes: block });
        let lvl = manager_level(level, gid, town_hall);
        if let Some(lvl) = lvl {
            spawn(s, lv, b, at, gid, lvl);
        }
        // the patrol points are laid with or without a spawn
        let r = row(s.overlay, gid, lvl.unwrap_or(0));
        patrol(s, b, at, r);
    }
}

fn patrol(s: &mut Setup, b: Ptr, at: Ptr, r: R<Row>) {
    let blds = super::buildings(s);
    let mut points = Vec::new();
    s.stage("guardian patrol points", |c| {
        let (radius, fp) = (r?.patrol, footprint(c, b)?);
        points = patrol_points(&mut |sx, sy| footprint_free(c, &blds, sx, sy, false), radius, fp)?;
        Ok(())
    });
    let list = s.alloc.heap(at + comp::POINTS).unwrap_or(0) & ADDR_MASK;
    s.img.objs.insert(list, Obj { pool: RUN_HEAP, bytes: point_bytes(&points) });
    s.stage("guardian patrol list", |c| w64(c, at + comp::POINTS, list));
}

pub fn point_bytes(points: &[(i32, i32)]) -> Vec<u8> {
    points.iter().flat_map(|p| [p.0, p.1]).flat_map(i32::to_le_bytes).collect()
}

/// The abilities of the character's level as birth slots, their level rows (+0x18) fixed to the static data's.
fn abilities(s: &mut Setup, ch: Ptr, data: Ptr, lvl: i32) -> Vec<AbilitySlot> {
    let mut gids = Vec::new();
    s.stage("guardian abilities", |c| {
        for i in 0..c.level_word(data, CHAR_LEVEL + 0x3c0, lvl, "CharacterData +0x3c0 abilities")? as u64 {
            gids.push((c.level_word(data, CHAR_LEVEL + 0x3c8 + i, lvl, "CharacterData +0x3c0 ability")? as u32,
                       c.level_word(data, CHAR_LEVEL + 0x3e0 + i, lvl, "CharacterData +0x3d0 ability level")? as i32));
        }
        Ok(())
    });
    let modifier = s.alloc.heap(ch + 0x38 + 8 * MODIFIER).unwrap_or(0) & ADDR_MASK;
    let mut out = Vec::new();
    for (i, (gid, level)) in gids.into_iter().enumerate() {
        let made = s.alloc.child(modifier, ABILITIES + 8 * i as u64, ABILITY);
        if let (Some(at), Some(data), Some((_, row))) = (s.make(made, ABILITY), s.def(gid), s.statics.ability(gid, level - 1)) {
            s.alloc.fix(vec![(at + 0x18, row)]);
            out.push(AbilitySlot { at, data, gid });
        }
    }
    out
}

/// Spawns the guardian at the centre of its building.
fn spawn(s: &mut Setup, lv: &Lv, b: Ptr, at: Ptr, gid: u32, lvl: i32) {
    let mut found = None;
    s.stage("guardian spawn", |_| {
        let r = row(s.overlay, gid, lvl)?;
        if r.amount != 1 {
            return missing(format!("unsupported ring of {} characters", r.amount));
        }
        found = Some(r);
        Ok(())
    });
    let Some(r) = found else { return };
    let next = s.img.objs.get(&lv.mgr).map_or(0, |o| {
        u32::from_le_bytes(o.bytes[NEXT_ID as usize..NEXT_ID as usize + 4].try_into().unwrap())
    });
    let made = s.def(r.character).zip(s.make(s.alloc.object(CHARACTER, GID_BASE + next), CHARACTER));
    let Some((data, ch)) = made else {
        *s.stops.entry(format!("guardian {gid}: no data head / allocator answer")).or_default() += 1;
        return;
    };
    let child = |s: &mut Setup, off: u64, pool: u8| {
        let a = s.alloc.child(ch, off, pool);
        s.make(a, pool).unwrap_or(0)
    };
    let (combat, hp, mov) = (child(s, 0x40, COMBAT), child(s, 0x48, HITPOINT), child(s, 0x58, MOVEMENT));
    let fixed = s.statics.slots(&s.img, s.overlay, r.character, combat, mov);
    s.alloc.fix(fixed.into_iter().chain([(hp + 0x50, 0)]).collect());
    let slots = abilities(s, ch, data, r.character_lvl);
    let heap10 = s.alloc.heap(ch + 0x10).unwrap_or(0) & ADDR_MASK;
    let born = Born { ch, combat, hp, mov, heap10, delta: s.statics.delta(), dump: s.alloc.words() };
    let mut order = Vec::new();
    let ok = s.stage("guardian spawn", |c| {
        let p = Place { data, level: lv.level, lvl: r.character_lvl, x: x(c, b)?, y: y(c, b)?, team: 1, release: true,
                        th_pct: None };
        place_troop(c, &born, &p, lv.mgr, &slots, &mut order)?;
        w64(c, ch + 0x58, 0)?;
        let mask = c.i32(ch, 0x34, "obj+0x34 component mask")?;
        w32(c, ch + 0x34, mask & !0x10)
    });
    s.img.objs.remove(&mov);
    if !ok {
        return;
    }
    if !order.is_empty() {
        let modifier = born.addr(ch + 0x38 + 8 * MODIFIER).unwrap_or(0);
        s.img.synth.insert(ch | 5, ability_list(modifier, &order));
    }
    let list = |off: u64| s.alloc.heap(at + off).unwrap_or(0) & ADDR_MASK;
    let (chars, flags) = (list(comp::CHARS), list(comp::FLAGS));
    s.img.objs.insert(chars, Obj { pool: RUN_HEAP, bytes: ch.to_le_bytes().to_vec() });
    s.img.objs.insert(flags, Obj { pool: RUN_HEAP, bytes: vec![0; 8] });
    s.stage("guardian combat_init", |c| {
        place_combat(c, &born)?;
        w32(c, combat + 0x278, INSIDE)?;
        w64(c, at + comp::CHARS, chars)?;
        w64(c, at + comp::FLAGS, flags)?;
        w32(c, at + comp::COUNT, 1)?;
        w32(c, at + comp::LVL, lvl)?;
        let attack = c.ptr(combat, 0x18, "combat+0x18 data")?;
        for (off, col) in [(comp::AIR, 0xd1), (comp::GROUND, 0xd2)] {
            let v = c.u8(attack, col, "data+0xd1 / +0xd2 AirTargets / GroundTargets")?;
            c.write(at + off, 1, v as u64, "guardian layers")?;
        }
        Ok(())
    });
}
