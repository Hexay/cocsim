//! Guardians: they patrol from a building and can leave it. Patrol points are laid again when hidden buildings are
//! revealed.
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::env_move::lay_paths;
use super::env_plan::keep_move_rngs;
use super::alloc::BirthAlloc;
use super::birth::{level_mgr, load_delta, path_lists};
use super::pass::Entry;
use super::tally::{Tally, bytes};
use crate::char_ctor::Born;
use crate::image::{Image, Obj, RUN_HEAP};
use crate::guardian::{CHARS, COUNT, GID, LVL, NEXT_AT, POINTS, T_GUARDIAN, clock, ready, release, row, wake};
use crate::mem::{ADDR_MASK, Mem, Ptr, R};
use crate::memory::{Memory, Overlay};
use crate::path_plan::PlanCalls;
use crate::patrol_points::{footprint, patrol_points};
use crate::setup::alloc::pool_len;
use crate::setup::building::BUILDING;
use crate::setup::guardian::point_bytes;
use crate::troop_place::{GID_BASE, NEXT_ID};
use std::collections::HashMap;

const MOVEMENT: u8 = 14;
const SLOT: usize = 0x38 + 8 * T_GUARDIAN as usize;

fn word(img: &Image, a: Ptr) -> Ptr {
    bytes(img, a, 8).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap()) & ADDR_MASK)
}

fn int(img: &Image, a: Ptr) -> i32 {
    bytes(img, a, 4).map_or(0, |b| i32::from_le_bytes(b.try_into().unwrap()))
}

/// (building, component) of every guardian component the image holds, in building order.
fn components(img: &Image) -> Vec<(Ptr, Ptr)> {
    let slot = |o: &Obj| u64::from_le_bytes(o.bytes[SLOT..SLOT + 8].try_into().unwrap()) & ADDR_MASK;
    let units = img.units();
    let may = units.guarded.get_or_init(|| img.objs.of_pool(BUILDING)
        .filter(|(_, o)| o.bytes.len() >= SLOT + 8 && o.bytes[0x36] >> (T_GUARDIAN - 16) & 1 != 0).map(|(a, _)| *a).collect());
    let mut v: Vec<(Ptr, Ptr)> = may.iter().map(|a| (*a, slot(&img.objs[a]))).filter(|(_, c)| img.objs.get(c).is_some_and(|o| o.pool == RUN_HEAP)).collect();
    v.sort_unstable();
    v
}

/// The guardians, by address, with the character id counter at their release (0: still inside).
pub(super) fn guardians(img: &Image) -> HashMap<Ptr, u32> {
    components(img).into_iter().flat_map(|(_, c)| {
        let (list, next) = (word(img, c + CHARS), int(img, c + NEXT_AT) as u32);
        (0..int(img, c + COUNT).max(0) as u64).map(move |k| (word(img, list + 8 * k), next))
    }).collect()
}

/// Component list 4 in insertion order: a guardian's movement joined at its release, after the characters made by then.
pub(super) fn order_movers(img: &Image, movers: &mut [Entry]) {
    let out = guardians(img);
    if out.values().any(|&n| n != 0) {
        movers.sort_by_key(|e| out.get(&e.owner).map_or((e.gid, 1), |n| (GID_BASE + n, 0)));
    }
}

/// One stage on `img` as a component tick runs it: its words, paths and movement states land when it returns Ok.
fn run<T>(img: &mut Image, t: &Image, overlay: &Overlay, f: impl FnOnce(&mut BattleEnv) -> R<T>) -> R<T> {
    let mut env = BattleEnv::new(Memory::new(img, overlay, None));
    (env.hp_t, env.t1, env.births) = (Some(t), Some(t), true);
    let r = env.attempt(f)?;
    let (writes, laid, rngs) = (std::mem::take(&mut env.m.writes), std::mem::take(&mut env.laid),
                                std::mem::take(&mut env.move_rngs));
    drop(env);
    img.lay_all(&writes, SHADOW);
    lay_paths(img, laid);
    keep_move_rngs(img, rngs);
    Ok(r)
}

fn stopped(tally: &mut Tally, what: &str, e: &str) {
    tally.fallbacks(&[format!("guardian {what} skipped: {e}")]);
}

/// Updates every guardian on a logic sub-step. True when one left its building.
pub fn tick(img: &mut Image, before: &Image, al: &dyn BirthAlloc, overlay: &Overlay, tally: &mut Tally) -> bool {
    let mut out = false;
    for (_, comp) in components(img) {
        let (gid, lvl) = (int(img, comp + GID) as u32, int(img, comp + LVL));
        let r = run(img, before, overlay, |c| {
            if !clock(c, comp)? || c.i32(comp, COUNT, "guardian+0x24 count")? == 0 {
                return Ok(None);
            }
            let Some(angle) = wake(c, comp, row(overlay, gid, lvl)?.activation)? else { return Ok(None) };
            Ok(Some((angle, ready(c, comp)?)))
        });
        let (angle, chars) = match r {
            Ok(Some(w)) => w,
            Ok(None) => continue,
            Err(e) => {
                stopped(tally, "guardian tick", &e.0);
                continue;
            }
        };
        for ch in chars {
            match leave(img, before, al, overlay, comp, ch, angle, (gid, lvl)) {
                Ok(()) => tally.tick("guardian: released"),
                Err(e) => stopped(tally, "guardian release", &e.0),
            }
            out = true;
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn leave(img: &mut Image, before: &Image, al: &dyn BirthAlloc, overlay: &Overlay, comp: Ptr, ch: Ptr, angle: i32,
         (gid, lvl): (u32, i32)) -> R<()> {
    let mov = al.word(ch + 0x58).unwrap_or(0) & ADDR_MASK;
    let born = Born { ch, combat: word(img, ch + 0x40), hp: word(img, ch + 0x48), mov, heap10: 0,
                      delta: load_delta(img).unwrap_or(0), dump: al };
    img.objs.insert(mov, Obj::new(MOVEMENT, vec![0; pool_len(MOVEMENT)]));
    path_lists(img, mov);
    let next = level_mgr(img).map_or(0, |(_, mgr)| int(img, mgr + NEXT_ID));
    let done = run(img, before, overlay, |c| {
        release(c, &born, comp, angle, &row(overlay, gid, lvl)?)?;
        c.set_i32(comp, NEXT_AT, next, "guardian release order")
    });
    if done.is_err() {
        img.objs.remove(&mov);
    }
    done
}

/// Lays the patrol points again on the map that includes the newly revealed buildings.
pub(super) fn re_lay(img: &mut Image, overlay: &Overlay, tally: &mut Tally) {
    for (bld, comp) in components(img) {
        let (gid, lvl) = (int(img, comp + GID) as u32, int(img, comp + LVL));
        let t = img.clone();
        let r = run(img, &t, overlay, |c| {
            let (radius, fp) = (row(overlay, gid, lvl)?.patrol, footprint(c, bld)?);
            patrol_points(&mut |sx, sy| c.load_passable(sx, sy), radius, fp)
        });
        match r {
            Ok(points) => {
                let list = word(img, comp + POINTS);
                img.objs.insert(list, Obj::new(RUN_HEAP, point_bytes(&points)));
                tally.tick("reveal 7080: guardian patrol points");
            }
            Err(e) => stopped(tally, "guardian patrol", &e.0),
        }
    }
}
