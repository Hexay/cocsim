//! Builds the copies of a Clone pulse and updates the spell's copy counters and budget.
use super::alloc::{Ask, BirthAlloc};
use super::birth::{build_troop, def_gid, level_mgr, stage};
use super::tally::Tally;
use crate::char_ctor::{HeapWords, w8, w32};
use crate::clone_spell::{Copy, clone_pulse};
use crate::image::{Image, Obj};
use crate::mem::{Mem, Ptr, missing};
use crate::memory::Overlay;
use super::env_spell::build_casts;
use super::hero::copy_picks;
use crate::troop_place::Place;

const CHARACTER: u8 = 0;
/// Run-only record of a Clone spell's originals list +0x170 (key spell | 5): 8-byte character addresses.
const ORIGINALS: u8 = 44;
const LIST: u64 = 5;

/// The originals of `spell` still in the level; empty at its first pulse (budget +0x1a0 unset), None when the run
/// did not see the pulses before.
fn originals(img: &Image, spell: Ptr) -> Option<Vec<Ptr>> {
    if (img.word(spell + 0x1a0)? as i32) < 0 {
        return Some(Vec::new());
    }
    let o = img.synth.get(&(spell | LIST)).filter(|o| o.pool == ORIGINALS)?;
    Some(o.bytes.chunks_exact(8).map(|b| u64::from_le_bytes(b.try_into().unwrap()))
        .filter(|p| img.objs.contains_key(p)).collect())
}

fn record(list: &[Ptr]) -> Obj {
    Obj { pool: ORIGINALS, bytes: list.iter().flat_map(|p| p.to_le_bytes()).collect() }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_clone(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, spell: Ptr,
                          tally: &mut Tally, born: &mut Vec<Ptr>) {
    let mut copy: Option<Copy> = None;
    let mut team = 0;
    let mut list = originals(img, spell);
    let got = stage(img, overlay, |c| {
        team = c.i32(spell, 0x150, "spell+0x150 team")?;
        copy = c.attempt(|c| clone_pulse(c, spell, list.as_mut()))?;
        Ok(())
    });
    if let Err(e) = got {
        tally.tick(&format!("clone: {}", e.0));
        return;
    }
    if let Some(l) = list {
        img.synth.insert(spell | LIST, record(&l));
    }
    let Some(k) = copy else { return };
    let gid = def_gid(img, k.data);
    let (Some(gid), Some((level, mgr))) = (gid, level_mgr(img)) else {
        tally.tick("clone: no data head / level / ObjMgr");
        return;
    };
    let Some(b) = al.object(img, overlay, Ask { pool: CHARACTER, data: gid }) else {
        tally.tick("clone: no birth record");
        return;
    };
    let p = Place { data: k.data, level, lvl: k.lvl, x: k.at.0, y: k.at.1, team, release: true, th_pct: None };
    let after = |c: &mut super::env::BattleEnv| {
        if team == 1 {
            return missing("unsupported defender copy");
        }
        w8(c, b.ch + 0x18f, 1)?;
        w32(c, b.ch + 0x1d0, k.life)?;
        w8(c, b.mov + 0x1a2, 0)?;
        for off in [0x198, 0x19c] {
            let n = c.i32(spell, off, "spell copy counter")?;
            w32(c, spell + off, n + 1)?;
        }
        w32(c, spell + 0x1a0, k.budget)
    };
    let built = build_troop(img, overlay, al, &b, &p, mgr, after, born);
    match built.and_then(|()| copy_picks(img, overlay, &b, k.data)) {
        Ok(casts) => {
            tally.tick("clone: built");
            born.extend(build_casts(img, casts, al, overlay, tally));
        }
        Err(e) => tally.tick(&format!("clone: {}", e.0)),
    }
}
