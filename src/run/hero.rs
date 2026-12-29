//! Deploys a hero and its pet at the placement position.
use super::alloc::{Ask, BirthAlloc};
use super::birth::{PlaceCmd, ability_gids, blank, def_gid, drop_unused_bunker, level_mgr, lists, stage};
use super::env_shot::RUN_HEAP;
use super::reflect::reserve_tables;
use super::hold_pick::{Pick, hold_pick};
use crate::bunker::{jumper, start_leap};
use crate::char_ctor::{Born, w8, w32, w64};
use crate::image::{Image, Obj};
use crate::hero_kit::HeroKit;
use crate::hit_spell::HitCast;
use crate::hero_place::{add_hero, hero_damage_percent, place_hero, place_pet, start_pet};
use crate::mem::{ADDR_MASK, Mem, Ptr, R, missing};
use crate::memory::Overlay;
use crate::troop_place::{Place, place_combat, place_combat_geared};

const CHARACTER: u8 = 0;
const JUMPER_MS: i32 = 3_600_000;
/// Index of the Town Hall data rows.
const TOWN_HALL: u32 = 14_000_000;
const TH_SCALE: u64 = 0x14c;

fn head(img: &Image, gid: u32) -> R<Ptr> {
    img.defs.keys().copied().find(|&a| def_gid(img, a) == Some(gid)).map_or_else(|| missing("no data head"), Ok)
}

/// ScaleByTHPercent of the attacking avatar's Town Hall.
pub(super) fn town_hall_percent(overlay: &Overlay, kit: &HeroKit) -> Option<i32> {
    overlay.bdata.get(&(TOWN_HALL + kit.town_hall as u32)).and_then(|r| r.get(&TH_SCALE)).map(|&v| v as i32)
}

/// Builds the hero of `cmd` (and its pet) on a copy of `img`; the copy replaces `img` when built. Built objects join
/// `born`, they and their records `made`; the placement picks' ability casts join `out_casts` (built by the caller
/// before the sub-step). Ok: what was built, and the pet (its ability start is the caller's).
#[allow(clippy::too_many_arguments)]
pub fn build_hero(img: &mut Image, cmd: &PlaceCmd, kits: &[HeroKit], al: &dyn BirthAlloc,
                  overlay: &Overlay, born: &mut Vec<Ptr>, out_casts: &mut Vec<HitCast>)
                  -> R<(&'static str, Option<Ptr>)> {
    let bare = HeroKit { hero: cmd.data, ..Default::default() };
    let kit = kits.iter().find(|k| k.hero == cmd.data).unwrap_or(&bare);
    let Some(b) = al.object(img, overlay, Ask { pool: CHARACTER, data: cmd.data }) else {
        return missing("no birth record");
    };
    let Some((level, mgr)) = level_mgr(img) else { return missing("no level / ObjMgr") };
    let th_pct = town_hall_percent(overlay, kit);
    let p = Place { data: head(img, cmd.data)?, level, lvl: cmd.level - 1, x: cmd.x, y: cmd.y, team: 0,
                    release: false, th_pct };
    let mut fr = img.clone();
    let mut gids = ability_gids(&mut fr, overlay, p.data, p.lvl);
    gids.extend(kit.items.iter().flat_map(|i| i.abilities.iter().map(|a| a.0)));
    let (slots, mut objs) = blank(&mut fr, al, &b, &gids);
    let mut order = Vec::new();
    let attack_speed = kit.items.iter().map(|i| i.attack_speed).sum();
    let mut jumper = false;
    let mut casts = Vec::new();
    let mut built = stage(&mut fr, overlay, |c| place_hero(c, &b, &p, kit, &slots, &mut order));
    drop_unused_bunker(&mut fr, &mut objs, b.ch);
    lists(&mut fr, &b, &order);
    let abilities: Vec<Ptr> = slots.iter().map(|s| s.at).collect();
    built = built.and_then(|()| stage(&mut fr, overlay, |c| add_hero(c, &b, &p, mgr).map(|j| jumper = j)))
        .map(|()| reserve_tables(&mut fr, overlay, &abilities))
        .and_then(|()| stage(&mut fr, overlay, |c| {
            place_combat_geared(c, &b, Some(attack_speed))?;
            let pct = hero_damage_percent(c, &p)?;
            w32(c, b.combat + 0x4cc, pct)
        }))
        .and_then(|()| if jumper { placement_pick(&mut fr, overlay, &b).map(|v| casts.extend(v)) } else { Ok(()) });
    let mut what = "hero built";
    let mut pet_ch = None;
    if let Some((pet, lvl)) = kit.pet {
        let Some(pb) = al.object(&fr, overlay, Ask { pool: CHARACTER, data: pet }) else {
            return missing("pet: no birth record");
        };
        let pp = Place { data: head(img, pet)?, level, lvl, x: cmd.x, y: cmd.y, team: 0, release: true, th_pct: None };
        let pgids = ability_gids(&mut fr, overlay, pp.data, pp.lvl);
        let (ps, mut pobjs) = blank(&mut fr, al, &pb, &pgids);
        let mut porder = Vec::new();
        let mut leaps = false;
        built = built.and_then(|()| stage(&mut fr, overlay, |c| place_pet(c, &pb, &pp, b.ch, mgr, &ps, &mut porder)));
        drop_unused_bunker(&mut fr, &mut pobjs, pb.ch);
        lists(&mut fr, &pb, &porder);
        let pabs: Vec<Ptr> = ps.iter().map(|s| s.at).collect();
        built = built.map(|()| reserve_tables(&mut fr, overlay, &pabs))
            .and_then(|()| stage(&mut fr, overlay, |c| start_pet(c, &pb, &pp, &porder).map(|j| leaps = j)))
            .and_then(|()| stage(&mut fr, overlay, |c| place_combat(c, &pb)))
            .and_then(|()| if leaps { placement_pick(&mut fr, overlay, &pb).map(|v| casts.extend(v)) } else { Ok(()) });
        fr.objs.remove(&pb.heap10);
        objs.extend(pobjs);
        what = "hero and pet built";
        pet_ch = Some(pb.ch);
    }
    built = built.and_then(|()| stage(&mut fr, overlay, |c| heroes_placed(c, &b, level)));
    fr.objs.remove(&b.heap10);
    if built.is_ok() {
        *img = fr;
        born.extend(objs.iter().map(|o| o.0));
        out_casts.extend(casts);
    }
    built.map(|()| (what, pet_ch))
}

/// A jumping troop gets a very long leap before its first target pick. Returns the spells the pick casts.
pub(super) fn jumper_pick(img: &mut Image, overlay: &Overlay, b: &Born, data: Ptr) -> R<Vec<HitCast>> {
    let mut jumps = false;
    stage(img, overlay, |c| {
        jumps = jumper(c, data)?;
        if jumps { start_leap(c, b.ch, JUMPER_MS) } else { Ok(()) }
    })?;
    if jumps { placement_pick(img, overlay, b) } else { Ok(Vec::new()) }
}

/// Target picks for an attacker's Clone copy. A Miner copy starts underground and untargetable.
pub(super) fn copy_picks(img: &mut Image, overlay: &Overlay, b: &Born, data: Ptr) -> R<Vec<HitCast>> {
    let mut casts = jumper_pick(img, overlay, b, data)?;
    let mut digs = false;
    stage(img, overlay, |c| {
        digs = c.def_word(data, 0x292, "CharacterData vt+0xe0 IsUnderground (+0x292)")? & 1 != 0;
        if digs {
            w32(c, b.combat + 0x278, JUMPER_MS)?;
            w8(c, b.combat + 0x27c, 1)?;
        }
        Ok(())
    })?;
    if digs {
        casts.extend(placement_pick(img, overlay, b)?);
    }
    Ok(casts)
}

/// The first target pick at placement. A Grand Warden also gathers its group here.
fn placement_pick(img: &mut Image, overlay: &Overlay, b: &Born) -> R<Vec<HitCast>> {
    const MEMBERS: u64 = 0x380;
    const GROWN: u64 = 0x14;
    let arr = b.dump.word(b.combat + MEMBERS).unwrap_or(0) & ADDR_MASK;
    let ours = arr != 0 && !img.objs.contains_key(&arr);
    if ours {
        // room for every character the pick could take; cut to the capacity below
        let room = img.objs.of_pool(0).count().max(GROWN as usize);
        img.objs.insert(arr, Obj::new(RUN_HEAP, vec![0; 8 * room]));
        poke(img, b.combat + MEMBERS, arr, 8);
        poke(img, b.combat + MEMBERS + 8, GROWN, 4);
    }
    let casts = hold_pick(img, overlay, b.combat, Pick::Placed)?;
    let cap = (0..4u64).filter_map(|i| img.byte(b.combat + MEMBERS + 8 + i)).rev().fold(0usize, |v, x| v << 8 | x as usize);
    if let Some(o) = img.objs.get_mut(&arr).filter(|_| ours) {
        o.bytes.resize(o.bytes.len().min(8 * cap.max(GROWN as usize)), 0);
    }
    // no group formed: the client never grew the array
    let held = |img: &Image| (0..8u64).any(|i| img.objs.get(&arr).is_some_and(|o| o.bytes[i as usize] != 0));
    if super::pool::is_buffer(arr) && !held(img) {
        img.objs.remove(&arr);
        poke(img, b.combat + MEMBERS, 0, 8);
        poke(img, b.combat + MEMBERS + 8, 0, 4);
    }
    Ok(casts)
}

fn poke(img: &mut Image, a: Ptr, v: u64, n: usize) {
    for (i, x) in v.to_le_bytes().into_iter().take(n).enumerate() {
        img.poke(a + i as u64, x);
    }
}

/// The level's placed hero lists are created by the first hero placed.
fn heroes_placed(c: &mut impl Mem, b: &crate::char_ctor::Born, level: Ptr) -> R<()> {
    if c.ptr(level, 0x288, "level+0x288 placed heroes")? != 0 {
        return Ok(());
    }
    for off in [0x288, 0x290] {
        w64(c, level + off, b.addr(level + off)?)?;
    }
    Ok(())
}
