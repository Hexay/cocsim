//! Reveals hidden buildings and traps and moves each defending hero to its nearest new patrol point.
use super::birth::{def_gid, stage};
use super::tally::Tally;
use crate::image::Image;
use crate::hero_flag_reveal::flag_refresh;
use crate::mem::{ADDR_MASK, Ptr};
use crate::memory::Overlay;
use crate::setup::alloc::{Alloc, Statics};
use crate::setup::level::Lv;
use crate::setup::{Setup, reveal::reveal};
use serde_json::Value;

const CHARACTER: u8 = 0;
const MOVEMENT: u8 = 14;

fn lv_of(img: &Image) -> Option<Lv> {
    let one = |p: u8| img.objs.iter().find(|(_, o)| o.pool == p).map(|(a, _)| *a);
    Some(Lv { gm: one(27)?, level: one(28)?, log: one(29)?, timer: one(32)?, mgr: one(33)? })
}

/// The 7080 commands of sub-step `m`; built objects join `made` (rule R1 skips them) and are returned.
#[allow(clippy::too_many_arguments)]
pub fn build_reveal(img: &mut Image, m: u32, cmds: &[(u32, Value)], alloc: &dyn Alloc, statics: &dyn Statics,
                    overlay: &Overlay, tally: &mut Tally) -> Vec<Ptr> {
    let mut born = Vec::new();
    for (_, cmd) in cmds.iter().filter(|c| c.0 == m) {
        let Some(lv) = lv_of(img) else {
            tally.tick("reveal 7080: no level singletons");
            continue;
        };
        let mut s = Setup::new(overlay, alloc, statics);
        s.img = std::mem::take(img);
        let out = reveal(&mut s, &lv, cmd);
        *img = std::mem::take(&mut s.img);
        for (what, n) in &s.stops {
            *tally.ticks.entry(format!("reveal 7080: {what}")).or_default() += *n as u64;
        }
        for r in out {
            if let Some(v) = r.made {
                tally.tick(if r.id / 1_000_000 == 504 { "reveal 7080: trap built" } else { "reveal 7080: building built" });
                born.extend(v);
            }
        }
    }
    born
}

fn u64_at(b: &[u8], o: usize) -> u64 {
    b.get(o..o + 8).map_or(0, |s| u64::from_le_bytes(s.try_into().unwrap()) & ADDR_MASK)
}

/// The defending heroes of the image with a base flag, by gid.
fn flag_heroes(img: &Image, overlay: &Overlay) -> Vec<Ptr> {
    let mut v: Vec<(u32, Ptr)> = img.objs.iter().filter(|(_, o)| o.pool == CHARACTER && o.bytes.len() >= 0x60)
        .filter(|(_, o)| def_gid(img, u64_at(&o.bytes, 0x18)).is_some_and(|g| overlay.hero_flags.contains_key(&g)))
        .filter(|(_, o)| img.objs.get(&u64_at(&o.bytes, 0x58))
            .is_some_and(|m| m.pool == MOVEMENT && u64_at(&m.bytes, 0x168) != 0))
        .map(|(a, o)| (u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap()), *a)).collect();
    v.sort_unstable();
    v.into_iter().map(|e| e.1).collect()
}

pub fn reveal_heroes(img: &mut Image, overlay: &Overlay, tally: &mut Tally) {
    for ch in flag_heroes(img, overlay) {
        let r = stage(img, overlay, |e| e.attempt(|e| flag_refresh(e, ch, overlay.home_town_hall)));
        match r {
            Ok(()) => tally.tick("reveal 7080: hero flag refresh"),
            Err(e) => tally.tick(&format!("reveal 7080: hero flag refresh: {}", e.0)),
        }
    }
}
