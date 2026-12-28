//! Builds the character for a deploy command. Only its addresses come from the recorded birth.
use super::env::BattleEnv;
use super::bunker::fill_bunker;
use super::cmd::Commands;
use super::copies::{clear_abilities, item_abilities, kit_of, place_copy};
use super::grant::start_deploy;
use super::squad::{run_squad, squad_of};
use super::tally::Tally;
use super::alloc::{Ask, BirthAlloc};
use crate::char_ctor::{Born, clevel};
use crate::image::{Image, Obj};
use crate::mem::{ADDR_MASK, Ptr, R};
use crate::memory::{Memory, Overlay};
use crate::modifier_ctor::AbilitySlot;
use crate::spell_place::{Cast, cast_spell};
use crate::troop_place::{Place, place_combat, place_member};

/// A replay command that creates an object: client sub-step it runs before, type, data gid, x / y (1/512 tile),
/// level (the plan's, 1-based).
#[derive(Clone, Copy, Debug)]
pub struct PlaceCmd {
    pub sub: u32,
    /// negative for a Clan Castle spell or deploy
    pub ct: i32,
    pub data: u32,
    pub x: i32,
    pub y: i32,
    pub level: i32,
}

const DEPLOY: u32 = 7962;
const CAST_SPELL: u32 = 7495;
pub(super) const HERO: u32 = 7731;
const CHARACTER: u8 = 0;
pub(super) const SPELL: u8 = 35;
const COMBAT: u8 = 12;
const HITPOINT: u8 = 13;
const MOVEMENT: u8 = 14;
const LEVEL: u8 = 28;
const OBJ_MGR: u8 = 33;
const BLD_COMBAT: u8 = 17;
const PATH: u8 = 30;
const WALLS: u8 = 31;
const ABILITY_LIST: u8 = 37;
const ABILITY: u8 = 38;
const BUNKER: u8 = 39;

fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

pub(super) fn def_gid(img: &Image, def: Ptr) -> Option<u32> {
    img.defs.gid_at(def)
}

/// The SpecialAbilityData GlobalIDs setLevel gives a character of `data` at `lvl` (modifier_ctor.rs).
pub(super) fn ability_gids(img: &mut Image, overlay: &Overlay, data: Ptr, lvl: i32) -> Vec<u32> {
    let mut out = Vec::new();
    let _ = stage(img, overlay, |c| {
        if clevel(c, data, 0x3d0, lvl, "CharacterData +0x3d0 SpecialAbilitiesLevel")? != 0 {
            for i in 0..clevel(c, data, 0x3c0, lvl, "CharacterData +0x3c0 abilities")? as u64 {
                out.push(clevel(c, data, 0x3c8 + i, lvl, "CharacterData +0x3c0 ability")? as u32);
            }
        }
        Ok(())
    });
    out
}

/// The record of a unit's abilities in list order. A recorded one holds only the first 8.
pub fn ability_list(modifier: u64, order: &[Ptr]) -> Obj {
    let mut b = vec![0u8; 0x10 + 8 * order.len().max(8)];
    b[0..4].copy_from_slice(&(order.len() as u32).to_le_bytes());
    b[8..16].copy_from_slice(&modifier.to_le_bytes());
    for (i, a) in order.iter().enumerate() {
        b[0x10 + 8 * i..0x18 + 8 * i].copy_from_slice(&a.to_le_bytes());
    }
    Obj { pool: ABILITY_LIST, bytes: b }
}

/// Load offset of the game program, found from a building combat component's vtable.
pub(super) fn load_delta(img: &Image) -> Option<u64> {
    img.objs.of_pool(BLD_COMBAT).find(|(_, o)| o.bytes.len() >= 8)
        .map(|(_, o)|(u64_at(&o.bytes, 0) & ADDR_MASK).wrapping_sub(crate::char_ctor::VT_COMBAT))
}

/// The LogicLevel and the ObjMgr of the image.
pub(super) fn level_mgr(img: &Image) -> Option<(Ptr, Ptr)> {
    let pool_obj = |p: u8| img.objs.pool(p).first().copied();
    Some((pool_obj(LEVEL)?, pool_obj(OBJ_MGR)?))
}

/// One stage on its own env over `img` (later stages read the earlier ones' words, memory.rs combat data).
pub(super) fn stage(img: &mut Image, overlay: &Overlay, f: impl FnOnce(&mut BattleEnv) -> R<()>) -> R<()> {
    let writes = {
        let mut env = BattleEnv::new(Memory::new(img, overlay, None));
        f(&mut env).map(|()| std::mem::take(&mut env.m.writes))
    }?;
    img.lay_all(&writes, 0);
    Ok(())
}

/// Runs the deploy and spell commands of sub-step `m`; built addresses join `made` (rule R1 skips them) and are
/// returned.
#[allow(clippy::too_many_arguments)]
pub fn run_places(img: &mut Image, m: u32, cmds: &Commands, al: &dyn BirthAlloc, overlay: &Overlay,
                  tally: &mut Tally) -> Vec<Ptr> {
    let mut born = Vec::new();
    for cmd in cmds.places.iter().filter(|c| c.sub == m) {
        if cmd.ct == super::recall::RECALL {
            super::recall::run_recall(img, cmd, overlay, tally);
            continue;
        }
        if cmd.ct == super::portal::PLACE_PORTAL {
            super::portal::run_place(img, overlay, cmd, &cmds.payload, tally);
            continue;
        }
        if let Some(sq) = squad_of(cmds, cmd) {
            run_squad(img, cmd, sq, al, overlay, &cmds.troops, tally, &mut born);
            continue;
        }
        let what = match cmd.ct.unsigned_abs() {
            DEPLOY if cmd.ct < 0 => "cc deploy",
            DEPLOY => "deploy",
            CAST_SPELL => "spell",
            HERO => {
                let (mut casts, from) = (Vec::new(), born.len());
                let built = super::hero::build_hero(img, cmd, &cmds.kits, al,overlay, &mut born,
                                                            &mut casts);
                match &built {
                    Ok(b) => tally.tick(&format!("place hero: {}", b.0)),
                    Err(e) => tally.lost("place hero", &e.0),
                }
                if built.is_ok() {
                    super::trap::placed(img, overlay, born[from], tally);
                }
                // the placement pick's aura casts exist before the sub-step (its 2b ticks them)
                born.extend(super::env_spell::build_casts(img, casts, al,overlay, tally));
                if let Ok((_, Some(pet))) = built {
                    born.extend(start_deploy(img, pet, al, overlay, &cmds.troops, tally));
                }
                continue;
            }
            _ => {
                tally.lost(&format!("place command {}", cmd.ct), "unsupported");
                continue;
            }
        };
        let pool = if cmd.ct.unsigned_abs() == DEPLOY { CHARACTER } else { SPELL };
        let Some(b) = al.object(img, overlay, Ask { pool, data: cmd.data }) else {
            tally.lost(&format!("place {what}"), "no birth record");
            continue;
        };
        let data = img.defs.head_of(cmd.data);
        let (Some((level, mgr)), Some(data)) = (level_mgr(img), data) else {
            tally.lost(&format!("place {what}"), "no level / ObjMgr / data head");
            continue;
        };
        let built = if pool == CHARACTER {
            let p = Place { data, level, lvl: cmd.level - 1, x: cmd.x, y: cmd.y, team: 0, release: false, th_pct: None };
            let built = build_deploy(img, overlay, al,&b, &p, mgr, (&cmds.troops, &[]), |_| Ok(()), &mut born);
            if built.is_ok() {
                match super::hero::jumper_pick(img, overlay, &b, data) {
                    Ok(casts) => born.extend(super::env_spell::build_casts(img, casts, al, overlay, tally)),
                    Err(e) => tally.lost(&format!("place {what}: jumper pick"), &e.0),
                }
                born.extend(start_deploy(img, b.ch, al, overlay, &cmds.troops, tally));
                super::trap::watched(img, overlay, b.ch, tally);
                super::trap::placed(img, overlay, b.ch, tally);
            }
            built
        } else {
            let mut fr = img.clone();
            let len = al.len(SPELL);
            fr.objs.insert(b.ch, Obj { pool: SPELL, bytes: vec![0; len] });
            fr.objs.insert(b.heap10, Obj { pool: 255, bytes: vec![0; 8] });
            let s = Cast { data, level, lvl: cmd.level - 1, x: cmd.x, y: cmd.y };
            let built = stage(&mut fr, overlay, |c| cast_spell(c, &b, &s, mgr, cmd.ct < 0));
            fr.objs.remove(&b.heap10);
            if built.is_ok() {
                *img = fr;
                born.push(b.ch);
            }
            built
        };
        match &built {
            Ok(()) => tally.tick(&format!("place {what}: built")),
            Err(e) => tally.lost(&format!("place {what}"), &e.0),
        }
    }
    born
}

/// Builds character `b` on a copy of `img`: placement stage 1 (troop_place.rs `place_troop`), combat_init, then
/// `after`. The copy replaces `img` when it built; a stop leaves the birth to rule R1, unless debugging (the
/// partial object is diffed). Built objects join `born`, they and their records `made`.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_troop(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, b: &Born, p: &Place,
                          mgr: Ptr, after: impl FnOnce(&mut BattleEnv) -> R<()>,
                          born: &mut Vec<Ptr>) -> R<()> {
    build_deploy(img, overlay, al,b, p, mgr, (&[], &[]), after, born)
}

/// `build_troop` of the attacker's own deploy: `troops` are its avatar's levels (a Siege Barracks' fill), `squad` the
/// abilities of the squad it belongs to.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_deploy(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, b: &Born, p: &Place,
                           mgr: Ptr, (troops, squad): (&[(u32, i32)], &[(u32, i32)]), after: impl FnOnce(&mut BattleEnv) -> R<()>, born: &mut Vec<Ptr>) -> R<()> {
    let mut fr = img.clone();
    let kit = kit_of(img, overlay, p);
    let given = img.synth.get(&(b.ch | 5)).filter(|_| kit.is_some()).cloned();
    let mut gids = ability_gids(&mut fr, overlay, p.data, p.lvl);
    gids.extend(kit.into_iter().flat_map(item_abilities));
    gids.extend(squad.iter().map(|g| g.0));
    let (slots, mut objs) = blank(&mut fr, al, b, &gids);
    let mut order = Vec::new();
    let built = match kit {
        Some(k) => place_copy(&mut fr, overlay, b, p, k, mgr, &slots, &mut order),
        None => stage(&mut fr, overlay, |c| place_member(c, b, p, mgr, squad, &slots, &mut order))
            .and_then(|()| stage(&mut fr, overlay, |c| place_combat(c, b))),
    };
    drop_unused_bunker(&mut fr, &mut objs, b.ch);
    lists(&mut fr, b, &order);
    if let Some(rec) = given {
        clear_abilities(&mut fr, &mut objs, b.ch, &order, rec);
    }
    let built = built.and_then(|()| stage(&mut fr, overlay, after))
        .and_then(|()| fill_bunker(&mut fr, overlay, al, b.ch, p.data, troops));
    fr.objs.remove(&b.heap10);
    if built.is_ok() {
        *img = fr;
        born.extend(objs.iter().map(|o| o.0));
    }
    built
}

/// A bunker `blank` made for a character whose ctor built none (bit 7 of +0x34 clear).
pub(super) fn drop_unused_bunker(fr: &mut Image, objs: &mut Vec<(Ptr, u8)>, ch: Ptr) {
    if fr.objs.get(&ch).is_some_and(|o| o.bytes[0x34] & 0x80 == 0) {
        objs.iter().filter(|o| o.1 == BUNKER).for_each(|o| drop(fr.objs.remove(&o.0)));
        objs.retain(|o| o.1 != BUNKER);
    }
}

/// The zeroed pool slots of newborn `b` (character, components, its abilities `gids`, a bunker) and base_ctor's heap
/// object (removed once built): the ability births and the (address, pool) of every object.
pub(super) fn blank(fr: &mut Image, al: &dyn BirthAlloc, b: &Born, gids: &[u32]) -> (Vec<AbilitySlot>, Vec<(Ptr, u8)>) {
    let slots = al.abilities(fr, b.ch, gids);
    let mut objs = vec![(b.ch, CHARACTER), (b.combat, COMBAT), (b.hp, HITPOINT), (b.mov, MOVEMENT)];
    objs.extend(slots.iter().map(|s| (s.at, ABILITY)));
    // a bunker character's component (bit 7, +0x70): bunker_ctor.rs
    objs.extend(al.bunker(b.ch).map(|a| (a, BUNKER)));
    for &(a, pool) in &objs {
        fr.objs.insert(a, Obj { pool, bytes: vec![0; al.len(pool)] });
    }
    fr.objs.insert(b.heap10, Obj { pool: 255, bytes: vec![0; 8] });
    (slots, objs)
}

/// The empty Path / Walls lists (mov | 1, mov | 2) of a new movement; its first plan writes them.
pub(crate) fn path_lists(img: &mut Image, mov: Ptr) {
    for (k, rec) in [(mov | 1, PATH), (mov | 2, WALLS)] {
        img.synth.insert(k, Obj { pool: rec, bytes: vec![0; 0x10] });
    }
}

/// The newborn's synthetic records: `path_lists` and, with abilities, the AbilityList (ch | 5) in `order`.
pub(super) fn lists(fr: &mut Image, b: &Born, order: &[Ptr]) {
    path_lists(fr, b.mov);
    if !order.is_empty() {
        fr.synth.insert(b.ch | 5, ability_list(b.addr(b.ch + 0xd0).unwrap_or(0), order));
    }
}
