//! Builds the secondary troops of a character killed this sub-step, in the same sub-step.
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::alloc::{Ask, BirthAlloc};
use super::birth::{ability_list, build_troop, def_gid, level_mgr, stage};
use super::inherit::inherit;
use super::hold_pick::{Pick, hold_pick};
use super::summon_list::{buffer, lay_buffer, list_child};
use crate::modifier_ctor::give_ability;
use crate::split::inherit_apply;
use super::tally::Tally;
use super::env_move::lay_paths;
use super::env_shot::add_births;
use crate::combat_tick::combat_tick;
use crate::hitpoint::hitpoint_tick;
use crate::memory::{Memory, Overlay, data_ctx};
use crate::char_ctor::{w8, w32, w64};
use crate::image::Image;
use crate::check_spawning::Kid;
use crate::death_spawn::death_spawn;
use crate::find_target::smart_healer_gate;
use crate::leap::leap_start;
use crate::bunker::start_leap;
use crate::mem::{ADDR_MASK, Mem, Ptr};
use crate::troop_place::Place;
use crate::writes::{Cover, Writes};
use std::collections::{HashMap, HashSet};

const CHARACTER: u8 = 0;
pub(super) const HOLD_MS: i32 = 3_600_000;

fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(b[o..o + 4].try_into().unwrap())
}

/// hp +0x20 of character `o`, if its hitpoint component is in the image.
fn hp_of(img: &Image, o: &[u8]) -> Option<i32> {
    img.objs.get(&(u64_at(o, 0x48) & ADDR_MASK)).filter(|h| h.bytes.len() >= 0x24).map(|h| i32_at(&h.bytes, 0x20))
}

/// Living characters with a SecondaryTroop, by GlobalID: the candidates of this sub-step's deaths.
pub fn spawners(img: &Image, overlay: &Overlay) -> Vec<(u32, Ptr)> {
    let mut v: Vec<(u32, Ptr)> = img.objs.of_pool(CHARACTER).filter(|(_, o)| o.bytes.len() >= 0x60)
        .filter(|(_, o)| {
            let secondary = def_gid(img, u64_at(&o.bytes, 0x18) & ADDR_MASK)
                .and_then(|g| overlay.bdata.get(&g)?.get(&0x118).copied());
            secondary.is_some_and(|s| s != 0) && hp_of(img, &o.bytes).is_some_and(|h| h > 0)
        })
        .map(|(&a, o)| (i32_at(&o.bytes, 0x30) as u32, a)).collect();
    v.sort_unstable();
    v
}

/// The `before` spawners the sub-step stage (2a-2d) killed on a logic sub-step: their hp +0x20 hit word (SHADOW,
/// env_hit.rs) in the stage's writes is ≤ 0.
pub fn stage_deaths(img: &Image, before: &[(u32, Ptr)], writes: &Writes) -> HashSet<Ptr> {
    before.iter().filter(|(_, ch)| {
        let Some(hp) = img.objs.get(ch).map(|o| u64_at(&o.bytes, 0x48) & ADDR_MASK) else { return false };
        matches!(writes.cover((hp + 0x20) | SHADOW, 4), Cover::All(v) if v as u32 as i32 <= 0)
    }).map(|e| e.1).collect()
}

/// Returns the characters built. On a logic step a child born before the passes takes both its combat and hitpoint
/// ticks, one born during the combat pass only its hitpoint tick.
#[allow(clippy::too_many_arguments)]
pub fn run_deaths(img: &mut Image, before: &[(u32, Ptr)], logic: Option<&HashSet<Ptr>>, overlay: &Overlay,
                  al: &dyn BirthAlloc, tally: &mut Tally) -> Vec<Ptr> {
    let mut all = Vec::new();
    for &(_, ch) in before {
        if img.objs.get(&ch).and_then(|o| hp_of(img, &o.bytes)).is_none_or(|h| h > 0) {
            continue;
        }
        let born = spawn_children(img, ch, overlay, al,tally);
        all.extend(match logic {
            Some(early) if !born.is_empty() => newborn_pass(img, overlay, born, early.contains(&ch), tally),
            _ => born,
        });
    }
    all
}

/// Builds children of units killed by the logic stage before the later pass, so that pass's target searches already see
/// them.
#[allow(clippy::too_many_arguments)]
pub fn spawn_early(img: &mut Image, before: &[(u32, Ptr)], early: &HashSet<Ptr>, overlay: &Overlay, al: &dyn BirthAlloc,
                   tally: &mut Tally, stage: Option<&Writes>) -> Vec<Ptr> {
    let mut born = Vec::new();
    for &(_, ch) in before.iter().filter(|p| early.contains(&p.1)) {
        // Children appear where the parent was moved to during this sub-step.
        for off in [0x20, 0x24].into_iter().filter(|_| stage.is_some()) {
            if let Cover::All(v) = stage.unwrap().cover(ch + off, 4) {
                img.set_i32(ch + off, v as u32 as i32);
            }
        }
        born.extend(spawn_children(img, ch, overlay, al,tally));
    }
    born
}

/// Component `off` (+0x40 combat, +0x48 hitpoint) of each built character, in creation order.
fn components(img: &Image, born: &[Ptr], off: usize) -> Vec<Ptr> {
    let mut v: Vec<(i32, Ptr)> = born.iter().filter_map(|a| img.objs.get(a).filter(|o| o.pool == CHARACTER)
        .map(|o| (i32_at(&o.bytes, 0x30), u64_at(&o.bytes, off) & ADDR_MASK))).collect();
    v.sort_unstable();
    v.into_iter().map(|e| e.1).collect()
}

/// Runs the combat ticks (when `ticks`) and hitpoint ticks of objects born this logic sub-step. Assumed: running them
/// after the whole pass is equivalent to running them at the end of each list.
pub(super) fn newborn_pass(img: &mut Image, overlay: &Overlay, born: Vec<Ptr>, ticks: bool, tally: &mut Tally)
                           -> Vec<Ptr> {
    for combat in components(img, &born, 0x40).into_iter().filter(|_| ticks) {
        let t = img.clone();
        let mut env = BattleEnv::new(Memory::new(img, overlay, data_ctx(img, combat)));
        (env.hp_t, env.t1, env.births) = (Some(&t), Some(&t), true);
        let r = env.attempt(|c| combat_tick(c, combat));
        let (writes, shots) = (std::mem::take(&mut env.m.writes), std::mem::take(&mut env.born));
        let paths = std::mem::take(&mut env.laid);
        drop(env);
        match r {
            Ok(_) => {
                writes.into_iter().filter(|(a, _)| a & SHADOW == 0).for_each(|(a, b)| {
                    img.poke(a, b);
                });
                lay_paths(img, paths);
                add_births(img, shots);
            }
            Err(e) => tally.tick(&format!("newborn combat tick: {}", e.0)),
        }
    }
    for hp in components(img, &born, 0x48) {
        let t = img.clone();
        let got = {
            let mut env = BattleEnv::new(Memory::new(img, overlay, None));
            env.hp_t = Some(&t);
            env.attempt(|c| hitpoint_tick(c, hp)).map(|()| std::mem::take(&mut env.m.writes))
        };
        match got {
            Ok(w) => w.into_iter().for_each(|(a, b)| {
                img.poke(a & !SHADOW, b);
            }),
            Err(e) => tally.tick(&format!("newborn hp tick: {}", e.0)),
        }
    }
    born
}

/// The children of dead character `ch`.
#[allow(clippy::too_many_arguments)]
fn spawn_children(img: &mut Image, ch: Ptr, overlay: &Overlay, al: &dyn BirthAlloc, tally: &mut Tally) -> Vec<Ptr> {
    let mut born = Vec::new();
    let datas: HashMap<u32, Ptr> = img.defs.keys().filter_map(|&a| def_gid(img, a).map(|g| (g, a))).collect();
    let mut kids = Vec::new();
    if let Err(e) = stage(img, overlay, |c| c.attempt(|c| death_spawn(c, ch, &datas)).map(|k| kids = k)) {
        tally.tick(&format!("death spawn: {}", e.0));
        return born;
    }
    for k in &kids {
        child(img, overlay, al,ch, k, "death spawn", tally, &mut born);
    }
    born
}

#[allow(clippy::too_many_arguments)]
pub(super) fn child(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, parent: Ptr, k: &Kid,
                    what: &str, tally: &mut Tally, born: &mut Vec<Ptr>) {
    let Some((level, mgr)) = level_mgr(img) else {
        tally.tick(&format!("{what}: no level / ObjMgr"));
        return;
    };
    let Some(b) = al.object(img, overlay, Ask { pool: CHARACTER, data: k.gid }) else {
        tally.tick(&format!("{what}: no birth record"));
        return;
    };
    let pdata = img.objs.get(&parent).map_or(0, |o| u64_at(&o.bytes, 0x18));
    let old_list = buffer(img, parent);
    let p = Place { data: k.data, level, lvl: k.lvl, x: k.at.0, y: k.at.1, team: k.team, release: true, th_pct: None };
    let given = k.given.map(|g| (g, al.abilities(img, b.ch, &[g.gid]).into_iter()
        .find(|s| s.data == g.data || s.gid == g.gid)));
    if let Some((g, None)) = given {
        tally.tick(&format!("{what}: no birth record of the given ability data={:#x}", g.data));
        return;
    }
    let given = given.and_then(|(g, s)| Some((g, s?)));
    // the modifier's list record first: the leap's healer gate reads it
    if let Some((_, s)) = &given {
        img.synth.insert(b.ch | 5, ability_list(b.addr(b.ch + 0xd0).unwrap_or(0), &[s.at]));
    }
    let after = |c: &mut super::env::BattleEnv| {
        if let Some((g, s)) = &given {
            give_ability(c, &b, s.data, g.lvl, s)?;
        }
        if let Some(life) = k.life {
            w8(c, b.ch + 0x18f, 1)?;
            w32(c, b.ch + 0x1d0, life)?;
            w8(c, b.mov + 0x1a2, 0)?;
        }
        for (o, v) in [(0x1e8, parent), (0x168, pdata)].into_iter().filter(|_| k.crew.is_none()) {
            w64(c, b.ch + o, v)?;
        }
        if let Some((dir, ms)) = k.leap {
            leap_start(c, b.mov, dir, ms, false)?;
            if ms > 0 && k.crew.is_none() && !smart_healer_gate(c, b.combat)? {
                let h = c.i32(b.mov, 0x6c, "mov+0x6c heading")?;
                w32(c, b.mov + 0x6c, (h + 180) % 360)?;
            }
        }
        if let Some(h) = k.face {
            w32(c, b.mov + 0x6c, h)?;
        }
        if let Some(w) = k.wait {
            w32(c, b.ch + 0x144, w)?;
            if w > 0 {
                w8(c, b.ch + 0x18d, 1)?;
            }
        }
        if k.hold {
            start_leap(c, b.ch, HOLD_MS)?;
        }
        if k.listed.is_some() {
            lay_buffer(c, al, parent)?;
        }
        k.inherit.as_ref().map_or(Ok(()), |i| inherit_apply(c, b.ch, b.hp, b.mov, i))
    };
    let built = build_troop(img, overlay, al,&b, &p, mgr, after, born)
        .and_then(|()| if k.hold { hold_pick(img, overlay, b.combat, Pick::Held).map(|_| ()) } else { Ok(()) })
        .and_then(|()| k.abilities_from.into_iter().flatten().try_for_each(|from| inherit(img, overlay, al, b.ch, from)))
        .inspect(|()| super::env_slow::birth_shield(img, b.hp, k.crew.unwrap_or(k.inherit.map_or(0, |i| i.shield))))
        .inspect(|()| if k.crew.is_none() { super::trap::watched(img, overlay, b.ch, tally) });
    if let Some(slot) = k.listed.filter(|_| built.is_ok()) {
        list_child(img, parent, old_list, slot, b.ch);
    }
    if let Some((m, leash)) = k.master.filter(|_| built.is_ok()) {
        let words = m.to_le_bytes().into_iter().enumerate().map(|(i, v)| (0x498 + i as u64, v))
            .chain(leash.to_le_bytes().into_iter().enumerate().map(|(i, v)| (0x32c + i as u64, v)));
        words.for_each(|(o, v)| {
            img.poke(b.combat + o, v);
        });
    }
    if given.is_some() && built.is_err() {
        img.synth.remove(&(b.ch | 5));
    }
    match built {
        Ok(()) => tally.tick(&format!("{what}: built")),
        Err(e) => tally.lost(what, &e.0),
    }
}
