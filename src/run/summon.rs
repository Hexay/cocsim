//! Builds the troops that spells summon.
use super::alloc::{Ask, BirthAlloc};
use super::birth::{build_troop, def_gid, level_mgr, stage};
use super::tally::Tally;
use crate::char_ctor::{w8, w32};
use crate::image::Image;
use crate::leap::leap_start;
use crate::mem::{Mem, Ptr, missing};
use crate::memory::Overlay;
use super::env_spell::build_casts;
use super::clones::build_clone;
use super::death::HOLD_MS;
use super::hero::jumper_pick;
use super::hold_pick::{Pick, hold_pick};
use crate::bunker::start_leap;
use crate::spell_summon::{Child, Kind, Summon, child_place, children, spawn_window};
use crate::trap_tick::snap_passable;
use crate::troop_place::Place;
use std::collections::HashMap;

const CHARACTER: u8 = 0;
/// Delay before a carried unit becomes active.
const CARRIED_DELAY_MS: i32 = 500;

/// Builds the queued pulses' children into `img`; built objects join `made` and are returned.
pub fn build_summons(img: &mut Image, pulses: Vec<Summon>, al: &dyn BirthAlloc, overlay: &Overlay,
                     tally: &mut Tally) -> Vec<Ptr> {
    let mut born = Vec::new();
    for p in pulses {
        match p.kind {
            Kind::Carried => carried(img, overlay, al,p, tally, &mut born),
            Kind::Clone => build_clone(img, overlay, al,p.spell, tally, &mut born),
            Kind::Troops => {}
        }
        if p.kind != Kind::Troops {
            continue;
        }
        let datas: HashMap<u32, Ptr> = img.defs.keys().filter_map(|&a| def_gid(img, a).map(|g| (g, a))).collect();
        let (mut kids, mut team, mut flag) = (Vec::new(), 0, 0);
        let got = stage(img, overlay, |c| {
            kids = children(c, p, &datas)?;
            team = c.i32(p.spell, 0x150, "spell+0x150 team")?;
            flag = c.i32(p.spell, 0x1a4, "spell+0x1a4")?;
            Ok(())
        });
        if let Err(e) = got {
            tally.lost("summon", &e.0);
            continue;
        }
        for k in &kids {
            child(img, overlay, al,k, team, flag, tally, &mut born);
        }
    }
    born
}

/// Drops a carried unit on the spot. A walker is moved to open ground, and nothing appears if there is none.
#[allow(clippy::too_many_arguments)]
fn carried(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, p: Summon, tally: &mut Tally, born: &mut Vec<Ptr>) {
    let (mut data, mut lvl, mut team, mut spot) = (0, 0, 0, None);
    let got = stage(img, overlay, |c| {
        data = c.ptr(p.spell, 0x1e8, "spell+0x1e8 carried data")?;
        lvl = c.i32(p.spell, 0x1f0, "spell+0x1f0 carried level")?;
        team = c.i32(p.spell, 0x150, "spell+0x150 team")?;
        if lvl < 0 || team == 1 {
            return missing("unsupported spell with no setLevel / defender");
        }
        spot = if c.def_word(data, 0x230, "CharacterData+0x230 IsFlying")? != 0 {
            Some((p.x, p.y))
        } else {
            let level = c.ptr(p.spell, 8, "spell+0x8 level")?;
            let window = spawn_window(c, level)?;
            snap_passable(c, p.x, p.y, window)?
        };
        Ok(())
    });
    if let Err(e) = got {
        tally.lost("carried", &e.0);
        return;
    }
    let Some((x, y)) = spot else {
        tally.tick("carried: no open subtile");
        return;
    };
    let gid = def_gid(img, data);
    let (Some(gid), Some((level, mgr))) = (gid, level_mgr(img)) else {
        tally.lost("carried", "no data head / level / ObjMgr");
        return;
    };
    let Some(b) = al.object(img, overlay, Ask { pool: CHARACTER, data: gid }) else {
        tally.lost("carried", "no birth record");
        return;
    };
    let pl = Place { data, level, lvl, x, y, team, release: true, th_pct: None };
    let after = |c: &mut super::env::BattleEnv| {
        w32(c, b.ch + 0x144, CARRIED_DELAY_MS)?;
        w8(c, b.ch + 0x18d, 1)?;
        w8(c, b.ch + 0x191, 1)?;
        let n = c.i32(p.spell, 0x1f4, "spell+0x1f4 carried count")?;
        w32(c, p.spell + 0x1f4, n - 1)
    };
    let built = build_troop(img, overlay, al, &b, &pl, mgr, after, born);
    match built.and_then(|()| jumper_pick(img, overlay, &b, data)) {
        Ok(casts) => {
            tally.tick("carried: built");
            born.extend(build_casts(img, casts, al, overlay, tally));
        }
        Err(e) => tally.lost("carried", &e.0),
    }
}

#[allow(clippy::too_many_arguments)]
fn child(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, k: &Child, team: i32, flag: i32,
         tally: &mut Tally, born: &mut Vec<Ptr>) {
    let Some((level, mgr)) = level_mgr(img) else {
        tally.lost("summon", "no level / ObjMgr");
        return;
    };
    let Some(b) = al.object(img, overlay, Ask { pool: CHARACTER, data: k.gid }) else {
        tally.lost("summon", "no birth record");
        return;
    };
    let p = child_place(k, level, team);
    let after = |c: &mut super::env::BattleEnv| {
        w32(c, b.ch + 0x144, k.delay)?;
        if k.delay > 0 {
            w8(c, b.ch + 0x18d, 1)?;
        }
        leap_start(c, b.mov, k.leap, k.leap_ms, false)?;
        if team == 1 {
            start_leap(c, b.ch, HOLD_MS)?;
        }
        if flag > 0 {
            w8(c, b.ch + 0x18f, 1)?;
            w32(c, b.ch + 0x1d0, flag)?;
            w8(c, b.mov + 0x1a2, 0)?;
        }
        Ok(())
    };
    let built = build_troop(img, overlay, al, &b, &p, mgr, after, born);
    let pick = |img: &mut Image| if team == 1 { hold_pick(img, overlay, b.combat, Pick::Held) } else { jumper_pick(img, overlay, &b, k.data) };
    match built.and_then(|()| pick(img)) {
        Ok(casts) => {
            tally.tick("summon: built");
            born.extend(build_casts(img, casts, al, overlay, tally));
        }
        Err(e) => tally.lost("summon", &e.0),
    }
}
