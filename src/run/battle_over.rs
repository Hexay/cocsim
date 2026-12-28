//! Decides when the battle is over: time out, surrender, no counted building standing or an attacker with nothing left
//! that can fight.
use super::battle_army::Army;
use super::env::BattleEnv;
use super::birth::{level_mgr, stage};
use super::bunker::slots_of;
use super::recall::any_recalled;
use super::tally::{Tally, bytes, data_gid};
use crate::battle_end::{attacker_counts, first_deploy, spell_counts, time_out};
use crate::image::{Image, Obj};
use crate::mem::{ADDR_MASK, Mem, Ptr, R};
use crate::memory::Overlay;
use crate::setup::level::GAME_MODE;
use crate::siege_portal::PORTAL_BUNKER;
use crate::fast_hash::FastMap as HashMap;
use crate::watch::Watch;
use std::sync::Arc;

const CHARACTER: u8 = 0;
const PROJECTILE: u8 = 1;
const SPELL: u8 = 35;
const MAY_END: u64 = 0x324;
/// globals FIX_CLAN_PORTAL_BATTLE_NOT_ENDING
const PORTAL_FIX: u64 = 0x2c6;

/// Why the battle ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Destroyed,
    Spent,
    Time,
    Surrender,
}

impl End {
    pub fn name(self) -> &'static str {
        match self {
            End::Destroyed => "destroyed",
            End::Spent => "spent",
            End::Time => "time",
            End::Surrender => "surrender",
        }
    }
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    b.get(o..o + 4).map_or(0, |s| i32::from_le_bytes(s.try_into().unwrap()))
}

fn ptr_at(b: &[u8], o: usize) -> Ptr {
    b.get(o..o + 8).map_or(0, |s| u64::from_le_bytes(s.try_into().unwrap()) & ADDR_MASK)
}

/// The state a recount event is told by: per object its phase, which only grows.
#[derive(Default)]
pub struct Seen {
    phase: HashMap<Ptr, u32>,
    shots: usize,
    /// the objects `phase` was read from
    sets: [Arc<Vec<Ptr>>; 3],
    watch: Watch,
}

impl Seen {
    /// Whether the sub-step that left `img` ran a recount.
    fn recounted(&mut self, img: &Image, overlay: &Overlay) -> bool {
        let shots = img.objs.pool(PROJECTILE).len();
        let landed = std::mem::replace(&mut self.shots, shots) > 0 && shots == 0;
        let sets = PHASED.map(|p| img.objs.pool(p));
        if self.sets.iter().zip(&sets).all(|(a, b)| Arc::ptr_eq(a, b)) {
            return self.follow(img, overlay) || landed;
        }
        let mut now = HashMap::with_capacity_and_hasher(self.phase.len(), Default::default());
        for (&a, o) in img.objs.of_pools(&PHASED) {
            if let Some(p) = phase(img, overlay, a, o) {
                now.insert(a, p);
            }
        }
        // an object without a phase change that left was held by its owner (a spell) or killed in the step
        let event = landed || now.iter().any(|(a, p)| self.phase.get(a).is_some_and(|q| p > q))
            || self.phase.iter().any(|(a, p)| *p < DONE && !now.contains_key(a));
        self.phase = now;
        let pairs = img.objs.of_pools(&PHASED).map(|(&a, o)| (a, hp_at(a, o))).collect();
        (self.sets, self.watch) = (sets, Watch::new(&img.objs, pairs));
        event
    }

    /// `recounted` while no object joined or left: the phases of those written since.
    fn follow(&mut self, img: &Image, overlay: &Overlay) -> bool {
        let mut event = false;
        for (i, a) in self.watch.changed(&img.objs) {
            let o = &img.objs[&a];
            let (was, now) = (self.phase.remove(&a), phase(img, overlay, a, o));
            event |= match (was, now) {
                (Some(q), Some(p)) => p > q,
                (Some(q), None) => q < DONE,
                (None, _) => false,
            };
            self.phase.extend(now.map(|p| (a, p)));
            self.watch.rebind(i, hp_at(a, o));
        }
        event
    }
}

const PHASED: [u8; 3] = [SPELL, CHARACTER, crate::setup::building::BUILDING];

/// The hitpoint component `phase` reads, the object itself for a spell.
fn hp_at(a: Ptr, o: &Obj) -> Ptr {
    if o.pool == SPELL { a } else { ptr_at(&o.bytes, 0x48) }
}

const DONE: u32 = 2;

fn phase(img: &Image, overlay: &Overlay, a: Ptr, o: &Obj) -> Option<u32> {
    if o.pool == SPELL {
        let flag = |i: usize| o.bytes.get(i).is_some_and(|b| *b != 0);
        return Some(if flag(0x15e) { DONE } else { flag(0x163) as u32 });
    }
    if o.pool != CHARACTER && o.pool != crate::setup::building::BUILDING {
        return None;
    }
    let hp = img.objs.get(&ptr_at(&o.bytes, 0x48))?;
    if i32_at(&hp.bytes, 0x20) > 0 {
        return Some(0);
    }
    if o.pool != CHARACTER {
        return Some(DONE);
    }
    let delay = overlay.bdata.get(&data_gid(img, a)).and_then(|r| r.get(&0x19c)).copied().unwrap_or(0);
    Some(1 + (i64::from(i32_at(&o.bytes, 0x130)) > delay) as u32)
}

fn portal_housing(img: &Image, army: &Army, overlay: &Overlay) -> Option<i32> {
    let bk = img.objs.iter().find(|(_, o)| o.pool == PORTAL_BUNKER).map(|(a, _)| *a)?;
    Some(army.housing_of(img, overlay, &slots_of(img, bk).unwrap_or_default()))
}

/// Why the battle may end. Event troops and special game modes are not considered.
fn tail(img: &Image, overlay: &Overlay, army: &Army, tally: &mut Tally) -> Option<End> {
    let (level, mgr) = level_mgr(img)?;
    let standing = bytes(img, level + 0x234, 4).map_or(0, |b| i32_at(&b, 0));
    if standing < 1 {
        return Some(End::Destroyed);
    }
    let portal = portal_housing(img, army, overlay);
    let reserve = match portal {
        Some(h) if overlay.globals.get(&PORTAL_FIX).is_some_and(|v| *v != 0) => h > 0,
        _ => army.cc_housing(overlay) > 0,
    };
    if reserve || army.waits(overlay) || portal.is_some_and(|h| h > 0) || any_recalled(img, mgr)
        || bytes(img, level + 0x5b8, 1).is_some_and(|b| b[0] != 0) {
        return None;
    }
    let cc = army.cc_housing(overlay);
    let mut left = false;
    let ran = read(img, overlay, |c| {
        for (&a, o) in img.objs.iter() {
            left |= match o.pool {
                CHARACTER => attacker_counts(c, a, army.is_siege(overlay, data_gid(img, a)), cc)?,
                SPELL => spell_counts(c, a)?,
                PROJECTILE => c.i32(a, 0x1c8, "projectile+0x1c8 team")? == 0,
                _ => false,
            };
            if left {
                break;
            }
        }
        Ok(())
    });
    if let Err(e) = ran {
        tally.tick(&format!("battle end tail: {}", e.0));
        return None;
    }
    (!left).then_some(End::Spent)
}

/// `f` on the image; its writes are dropped.
fn read(img: &Image, overlay: &Overlay, f: impl FnOnce(&mut BattleEnv) -> R<()>) -> R<()> {
    f(&mut BattleEnv::new(crate::memory::Memory::new(img, overlay, None)))
}

/// The timer's start, by the first deploy of sub-step `m` (before its commands run).
pub(super) fn start_timer(img: &mut Image, overlay: &Overlay, tally: &mut Tally) {
    let Some(gm) = game_mode(img) else { return };
    let mut started = false;
    match stage(img, overlay, |c| first_deploy(c, gm).map(|s| started = s)) {
        Ok(()) if started => tally.tick("battle timer: started"),
        Ok(()) => {}
        Err(e) => tally.tick(&format!("battle timer: {}", e.0)),
    }
}

pub(super) fn game_mode(img: &Image) -> Option<Ptr> {
    img.objs.pool(GAME_MODE).first().copied()
}

/// Whether the battle is over after sub-step `m`; writes level +0x324 / +0x325. The end itself is battle_close.rs.
pub(super) fn over(img: &mut Image, overlay: &Overlay, m: u32, surrender: bool, army: &mut Army, seen: &mut Seen,
                   tally: &mut Tally) -> Option<End> {
    check(img, overlay, m, surrender, army, seen, tally)
}

fn check(img: &mut Image, overlay: &Overlay, m: u32, surrender: bool, army: &mut Army, seen: &mut Seen,
         tally: &mut Tally) -> Option<End> {
    army.follow(img, overlay);
    let recounted = seen.recounted(img, overlay);
    let level = level_mgr(img)?.0;
    let end = if surrender { Some(End::Surrender) } else if recounted { tail(img, overlay, army, tally) } else { None };
    if let Some(e) = end {
        img.poke(level + MAY_END, 1);
        img.poke(level + MAY_END + 1, (e == End::Surrender) as u8);
        return end;
    }
    let gm = game_mode(img)?;
    let mut out = false;
    if let Err(e) = read(img, overlay, |c| time_out(c, gm, m).map(|t| out = t)) {
        tally.tick(&format!("battle timer seconds: {}", e.0));
    }
    out.then_some(End::Time)
}
