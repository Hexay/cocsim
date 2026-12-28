//! Deploys a squad, placing every member at its own spot with its spawn delay.
use super::alloc::{Ask, BirthAlloc};
use super::birth::{PlaceCmd, build_deploy, def_gid, level_mgr, stage};
use super::cmd::Commands;
use super::grant::start_deploy;
use super::tally::Tally;
use crate::char_ctor::{w8, w32, w64};
use crate::image::Image;
use crate::hero_place::spawn_delay;
use crate::mem::{Mem, Ptr, R, missing};
use crate::memory::Overlay;
use crate::squad_place::{Member, Squad, member_spot, tap_snap};
use crate::troop_place::{GID_BASE, NEXT_ID, Place};

const SQUADS: u64 = 0x3b0;

pub(super) fn squad_of<'a>(cmds: &'a Commands, cmd: &PlaceCmd) -> Option<&'a Squad> {
    cmds.squads.iter().find(|s| s.gid == cmd.data)
}

/// Places `sq` at the command's tap; a member that stops is left to rule R1.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_squad(img: &mut Image, cmd: &PlaceCmd, sq: &Squad, al: &dyn BirthAlloc, overlay: &Overlay,
                        troops: &[(u32, i32)], tally: &mut Tally, born: &mut Vec<Ptr>) {
    let tap = (cmd.x, cmd.y);
    let (mut snap, mut index) = (None, 0);
    let Some((level, _)) = level_mgr(img) else { return };
    let start = stage(img, overlay, |c| {
        snap = tap_snap(c, tap)?;
        if snap.is_some() {
            index = c.i32(level, SQUADS, "level+0x3b0 squads placed")?;
            w32(c, level + SQUADS, index + 1)?;
        }
        Ok(())
    });
    let snap = match (start, snap) {
        (Ok(()), Some(s)) => s,
        (Ok(()), None) => return tally.tick("place squad: no deployable subtile"),
        (Err(e), _) => return tally.tick(&format!("place squad: {}", e.0)),
    };
    for m in &sq.members {
        for i in 0..m.count {
            match member(img, m, i, tap, snap, index, al,overlay, born) {
                Ok(ch) => {
                    tally.tick("place squad member: built");
                    born.extend(start_deploy(img, ch, al, overlay, troops, tally));
                }
                Err(e) => tally.tick(&format!("place squad member: {}", e.0)),
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn member(img: &mut Image, m: &Member, i: i32, tap: (i32, i32), snap: (i32, i32), index: i32, al: &dyn BirthAlloc,
          overlay: &Overlay, born: &mut Vec<Ptr>) -> R<Ptr> {
    let Some((level, mgr)) = level_mgr(img) else { return missing("no level / ObjMgr") };
    let Some(data) = img.defs.keys().copied().find(|&a| def_gid(img, a) == Some(m.data)) else {
        return missing("no data head");
    };
    let (mut at, mut gid) = ((0, 0), 0);
    stage(img, overlay, |c| {
        at = member_spot(c, level, tap, snap, m, data, i)?;
        gid = GID_BASE.wrapping_add(c.i32(mgr, NEXT_ID, "ObjMgr next id")? as u32);
        Ok(())
    })?;
    let Some(b) = al.object(img, overlay, Ask { pool: 0, data: m.data }) else {
        return missing("no birth record");
    };
    let p = Place { data, level, lvl: m.lvl, x: at.0, y: at.1, team: 0, release: false, th_pct: None };
    let squad_words = |c: &mut super::env::BattleEnv| {
        spawn_delay(c, b.ch, m.delay(i))?;
        w8(c, b.ch + 0x14c, u8::from(m.delay(i) > 0))?;
        w32(c, b.ch + 0x1f0, index)?;
        w64(c, b.ch + 0x1f8, b.addr(b.ch + 0x1f8)?)
    };
    build_deploy(img, overlay, al, &b, &p, mgr, (&[], &m.given), squad_words, born)?;
    let casts = super::hero::jumper_pick(img, overlay, &b, data)?;
    if casts.is_empty() { Ok(b.ch) } else { missing("unsupported casts of a squad jumper's placement pick") }
}
