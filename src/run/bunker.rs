//! Bunkers releasing their units: each runs after the combat, hitpoint and movement passes, so a released unit first
//! acts on the next logic step.
use super::alloc::{Ask, BirthAlloc};
use super::birth::{build_troop, def_gid, level_mgr, stage};
use super::portal::{Payload, real_data, run_portals};
use super::tally::Tally;
use crate::bunker::{Release, Slot, bunker_tick, jumper, start_leap};
use crate::siege_portal::PORTAL_BUNKER;
use crate::bunker_ctor::{ENTRIES, bunker_of, bunker_set_level};
use crate::mem::{R, missing};
use crate::image::{Image, Obj};
use crate::mem::{ADDR_MASK, Mem, Ptr};
use crate::memory::Overlay;
use crate::troop_place::Place;
use std::collections::HashSet;

const BUNKER: u8 = 39;
const CHARACTER: u8 = 0;
const BUILDING: u8 = 3;
/// Leap time for a released jumper.
const RELEASE_LEAP_MS: i32 = 3_600_000;
const SLOT: usize = 16;
const SLOT_POOL: u8 = 40;
/// Pseudo columns for the GlobalIDs of the two bunker troops.
const BUNKER_TROOPS: [u64; 2] = [0x7ec, 0x7e8];

fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// The BunkerSlots record of `slots`.
pub(crate) fn slot_record(slots: &[Slot]) -> Obj {
    let mut b = vec![0u8; 8 + SLOT * slots.len().max(1)];
    b[0..4].copy_from_slice(&(slots.len() as u32).to_le_bytes());
    for (i, s) in slots.iter().enumerate() {
        let o = 8 + SLOT * i;
        b[o..o + 8].copy_from_slice(&s.data.to_le_bytes());
        b[o + 8..o + 12].copy_from_slice(&s.level.to_le_bytes());
        b[o + 12..o + 16].copy_from_slice(&s.count.to_le_bytes());
    }
    Obj { pool: SLOT_POOL, bytes: b }
}

pub(super) fn slots_of(img: &Image, bk: Ptr) -> Option<Vec<Slot>> {
    let r = &img.synth.get(&(bk | 4))?.bytes;
    let n = (i32_at(r, 0).max(0) as usize).min((r.len() - 8) / SLOT);
    Some((0..n).map(|i| {
        let o = 8 + SLOT * i;
        Slot { data: u64_at(r, o) & ADDR_MASK, level: i32_at(r, o + 8), count: i32_at(r, o + 12) }
    }).collect())
}

pub(super) fn set_slots(img: &mut Image, bk: Ptr, slots: &[Slot]) {
    let Some(rec) = img.synth.get_mut(&(bk | 4)) else { return };
    let new = slot_record(slots).bytes;
    let n = new.len().min(rec.bytes.len());
    rec.bytes[..n].copy_from_slice(&new[..n]);
    rec.bytes[n..].fill(0);
}

/// Takes one unit from the first slot of that data and level, removing the slot with its last unit.
pub(super) fn remove_unit(img: &mut Image, bk: Ptr, data: Ptr, level: i32) {
    let Some(rec) = img.synth.get_mut(&(bk | 4)) else { return };
    let r = &mut rec.bytes;
    let n = (i32_at(r, 0).max(0) as usize).min((r.len() - 8) / SLOT);
    let Some(i) = (0..n).find(|&i| u64_at(r, 8 + SLOT * i) & ADDR_MASK == data && i32_at(r, 16 + SLOT * i) == level)
        else { return };
    let at = 8 + SLOT * i + 12;
    let count = i32_at(r, at);
    if count > 1 {
        r[at..at + 4].copy_from_slice(&(count - 1).to_le_bytes());
        return;
    }
    r.copy_within(8 + SLOT * (i + 1)..8 + SLOT * n, 8 + SLOT * i);
    r[8 + SLOT * (n - 1)..8 + SLOT * n].fill(0);
    r[0..4].copy_from_slice(&((n - 1) as u32).to_le_bytes());
}

/// Creates data heads for slot units the image has none of, matching them to the character's bunker troops or the Clan
/// Castle units.
fn name_slots(img: &mut Image, overlay: &Overlay, bk: Ptr, slots: &[Slot], cc: &[(u32, i32)],
              attack_cc: &[(u32, i32)]) {
    if slots.iter().all(|s| s.data == 0 || img.defs.contains_key(&s.data)) {
        return;
    }
    let owner = img.objs.get(&bk).map_or(0, |o| u64_at(&o.bytes, 8) & ADDR_MASK);
    let is_char = img.objs.get(&owner).is_some_and(|o| o.pool == CHARACTER);
    let cc = if is_char { attack_cc } else { cc };
    let mut gids = Vec::new();
    if is_char {
        let _ = stage(img, overlay, |c| {
            let od = c.ptr(owner, 0x18, "owner+0x18 data")?;
            for off in BUNKER_TROOPS {
                gids.push(c.def_word(od, off, "CharacterData BunkerTroops gid")? as u32);
            }
            Ok(())
        });
    }
    let troops = gids.iter().any(|&g| g != 0);
    let mut known: HashSet<u32> = img.defs.keys().filter_map(|&a| def_gid(img, a)).collect();
    for s in slots {
        if s.data == 0 || img.defs.contains_key(&s.data) {
            continue;
        }
        let gid = if troops {
            // setLevel fills the slots in BunkerTroops order; a slot whose entry has a head is named already
            gids.iter().copied().find(|&g| g != 0 && !known.contains(&g)).unwrap_or(0)
        } else {
            let mut m = cc.iter().filter(|u| u.1 == s.level && !known.contains(&u.0));
            match (m.next(), m.next()) {
                (Some(u), None) => u.0,
                _ => 0,
            }
        };
        if gid != 0 {
            name(img, s.data, gid);
            known.insert(gid);
        }
    }
    if !troops {
        name_by_order(img, overlay, slots, cc, &known);
    }
}

fn name(img: &mut Image, data: Ptr, gid: u32) {
    let mut h = vec![0u8; 0x40];
    h[0x18..0x1c].copy_from_slice(&gid.to_le_bytes());
    img.defs.insert(data, h);
}

/// Names the Clan Castle slots the level match missed. Slots are sorted by housing, GlobalID and level, so unnamed
/// slots pair with unnamed units in that order.
fn name_by_order(img: &mut Image, overlay: &Overlay, slots: &[Slot], cc: &[(u32, i32)], known: &HashSet<u32>) {
    let mut open: Vec<Ptr> = Vec::new();
    for s in slots.iter().filter(|s| s.data != 0 && !img.defs.contains_key(&s.data)) {
        if !open.contains(&s.data) {
            open.push(s.data);
        }
    }
    let housing = |g: u32, l: i32| overlay.data.get(&g).and_then(|r| r.get(&0x10500))
        .and_then(|v| v.get(l.max(0) as usize).or(v.last()).copied()).unwrap_or(0);
    let mut units: Vec<(i64, u32, i32)> = cc.iter().filter(|u| !known.contains(&u.0)).map(|u| (housing(u.0, u.1), u.0, u.1))
        .collect();
    units.sort_unstable();
    units.dedup_by_key(|u| u.1);
    // releases empty the slots front first: with every slot unnamed, the rest are the last units of that order
    let all_open = slots.iter().all(|s| s.data == 0 || open.contains(&s.data));
    if open.is_empty() || open.len() > units.len() || (open.len() < units.len() && !all_open) {
        return;
    }
    let tail = units.split_off(units.len() - open.len());
    for (d, u) in open.into_iter().zip(tail) {
        name(img, d, u.1);
    }
}

/// Bunkers in list-7 order: buildings' (load) before characters' and portals', those by gid.
fn bunkers(img: &Image) -> Vec<Ptr> {
    let mut v: Vec<(bool, u32, Ptr)> = img.objs.of_pools(&[BUNKER, PORTAL_BUNKER])
        .filter(|(_, o)| o.bytes.len() >= 0x80)
        .filter_map(|(a, o)| {
            let owner = img.objs.get(&(u64_at(&o.bytes, 8) & ADDR_MASK))?;
            let gid = (owner.bytes.len() >= 0x34).then(|| i32_at(&owner.bytes, 0x30) as u32).unwrap_or(0);
            Some((owner.pool != BUILDING, gid, *a))
        }).collect();
    v.sort_unstable();
    v.into_iter().map(|e| e.2).collect()
}

/// Runs every bunker on the image after logic sub-step's pass (pure: after the portals of the step's siege deaths);
/// returns the characters built (pure).
#[allow(clippy::too_many_arguments)]
pub fn run_bunkers(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, cc: &[(u32, i32)],
                   payload: &Payload, tally: &mut Tally) -> Vec<Ptr> {
    let mut born = Vec::new();
    run_portals(img, overlay, payload, tally);
    let attack_cc: Vec<(u32, i32)> = payload.units.iter().map(|u| (u.0, u.1)).collect();
    for bk in bunkers(img) {
        let Some(mut slots) = slots_of(img, bk) else {
            tally.lost("bunker", "no slot record");
            continue;
        };
        name_slots(img, overlay, bk, &slots, cc, &attack_cc);
        // Order does not matter, as the layers of all units found are combined.
        let chars: Vec<Ptr> = img.objs.of_pool(CHARACTER).filter(|(_, o)| o.bytes.len() >= 0x60)
            .map(|(a, _)| *a).collect();
        let mut rel = None;
        let before = slots.clone();
        if let Err(e) = stage(img, overlay, |c| bunker_tick(c, bk, &mut slots, &chars).map(|r| rel = r)) {
            tally.lost("bunker", &e.0);
            continue;
        }
        if slots != before {
            set_slots(img, bk, &slots);
        }
        let Some(rel) = rel else { continue };
        remove_unit(img, bk, rel.data, rel.level);
        release(img, overlay, al, &rel, tally, &mut born);
    }
    born
}

#[allow(clippy::too_many_arguments)]
fn release(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, rel: &Release, tally: &mut Tally, born: &mut Vec<Ptr>) {
    let data = match rel.variant {
        0 => real_data(img, rel.data),
        g => img.defs.head_of(g),
    };
    let gid = data.and_then(|d| def_gid(img, d));
    let (Some(data), Some(gid), Some((level, mgr))) = (data, gid, level_mgr(img)) else {
        tally.lost("bunker release", "no data head / level / ObjMgr");
        return;
    };
    let Some(b) = al.object(img, overlay, Ask { pool: CHARACTER, data: gid }) else {
        tally.lost("bunker release", &format!("no birth record of {gid}"));
        return;
    };
    let p = Place { data, level, lvl: rel.level, x: rel.at.0, y: rel.at.1, team: rel.team, release: true, th_pct: None };
    let (jump, slot_data) = (rel.jump, (rel.variant != 0).then_some(rel.data));
    let leap = |c: &mut super::env::BattleEnv| {
        if let Some(d) = slot_data {
            c.write(b.ch + 0x1e0, 8, d, "char+0x1e0 bunker slot data")?;
        }
        c.write(b.ch + 0x191, 1, 1, "char+0x191")?;
        if jump || jumper(c, data)? { start_leap(c, b.ch, RELEASE_LEAP_MS) } else { Ok(()) }
    };
    match build_troop(img, overlay, al, &b, &p, mgr, leap, born) {
        Ok(()) => {
            tally.tick("bunker release: built");
            super::trap::watched(img, overlay, b.ch, tally);
            super::trap::placed(img, overlay, b.ch, tally);
        }
        Err(e) => tally.lost("bunker release", &e.0),
    }
}

/// Fills the bunker of a newly created bunker character and returns the slot record's key. `troops` holds the
/// attacker's levels and is empty for a defender.
pub(super) fn fill_bunker(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, ch: Ptr, data: Ptr, troops: &[(u32, i32)])
                          -> R<()> {
    let (mut bk, mut gids) = (0, Vec::new());
    stage(img, overlay, |c| {
        bk = bunker_of(c, ch)?;
        let n = c.def_word(data, ENTRIES, "CharacterData BunkerTroops entries")? as usize;
        for off in BUNKER_TROOPS.iter().take(n) {
            gids.push(c.def_word(data, *off, "CharacterData BunkerTroops gid")? as u32);
        }
        Ok(())
    })?;
    if bk == 0 {
        return Ok(());
    }
    let Some(rec) = al.slots(img, overlay).filter(|r| r.bytes.len() >= 8 + SLOT) else {
        return missing("bunker slot record of a newborn (no recorded entry)");
    };
    let len = rec.bytes.len();
    img.synth.insert(bk | 4, rec);
    if gids.is_empty() {
        return Ok(());
    }
    let held = slots_of(img, bk).unwrap_or_default();
    name_slots(img, overlay, bk, &held, &[], &[]);
    let mut entries = Vec::new();
    for g in gids {
        let Some(d) = img.defs.keys().copied().find(|&a| def_gid(img, a) == Some(g)) else {
            return missing(format!("BunkerTroops {g}: no data head"));
        };
        let own = troops.iter().find(|t| t.0 == g).map_or(0, |t| t.1);
        entries.push((d, (!troops.is_empty()).then_some(own)));
    }
    let mut filled = Vec::new();
    stage(img, overlay, |c| bunker_set_level(c, ch, data, &entries).map(|s| filled = s))?;
    let slots: Vec<Slot> = entries.iter().zip(filled).filter(|(_, s)| s.1 > 0)
        .map(|(e, (level, count))| Slot { data: e.0, level, count }).collect();
    let mut rec = slot_record(&slots);
    rec.bytes.resize(len.max(rec.bytes.len()), 0);
    img.synth.insert(bk | 4, rec);
    Ok(())
}
