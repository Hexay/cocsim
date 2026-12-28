//! Updates every trap and builds the units that traps release.
use super::env::BattleEnv;
use super::env_hit::SHADOW;
use super::env_shot::add_births;
use super::env_slow::apply_slows;
use super::alloc::{Ask, BirthAlloc};
use super::birth::{build_troop, def_gid, level_mgr, stage};
use super::death::{run_deaths, spawners};
use super::spawn::{BornIn, build_spawns};
use super::kill_order::{build_casts_deaths, in_kill_order};
use super::pass_order::regular;
use super::tally::Tally;
use crate::bunker::start_leap;
use crate::char_ctor::{w8, w32};
use crate::check_spawning::Kid;
use crate::image::Image;
use crate::hit_spell::HitCast;
use crate::mem::{Ptr, R};
use crate::memory::{Memory, Overlay};
use crate::spell_watch::notify_watchers;
use crate::trap_hit::trap_hit;
use crate::trap_single::throw_all;
use crate::trap_tick::{Head, Pulse, pulse_spot, trap_after_hit, trap_clock, trap_head};
use crate::trap_trigger::{placement_check, trigger_tick};
use crate::troop_place::Place;

const TRAP: u8 = 2;
const TRIGGER: u8 = 23;
const CHARACTER: u8 = 0;
/// Leap time and release delay of a unit released by a trap.
const PULSE_LEAP_MS: i32 = 3_600_000;
const PULSE_DELAY_MS: i32 = 200;

/// Traps in the order the game updates them. War bases and revealed traps go by descending id, a regular village
/// ascending.
pub fn trap_order(v: &mut [(u32, Ptr)], regular: bool) {
    v.sort_unstable();
    if !regular {
        v.reverse();
    }
}

fn traps(img: &Image) -> Vec<Ptr> {
    let mut v: Vec<(u32, Ptr)> = img.objs.of_pool(TRAP).filter(|(_, o)| o.bytes.len() >= 0x1e8)
        .map(|(a, o)| (u32::from_le_bytes(o.bytes[0x30..0x34].try_into().unwrap()), *a)).collect();
    trap_order(&mut v, regular(img));
    v.into_iter().map(|e| e.1).collect()
}

/// Checks the triggers before the object updates, which count down the waits they read. Order between triggers does not
/// matter.
pub fn run_triggers(img: &mut Image, overlay: &Overlay, tally: &mut Tally) {
    let triggers: Vec<Ptr> = img.objs.of_pool(TRIGGER).filter(|(_, o)| o.bytes.len() >= 0x2c)
        .map(|(a, _)| *a).collect();
    for t in triggers {
        if let Err(e) = hit_stage(img, overlay, false, tally, |c| c.attempt(|c| trigger_tick(c, t))) {
            tally.tick(&format!("trap trigger: {}", e.0));
        }
    }
}

/// Applies active spells, such as Invisibility, to a newly placed troop.
pub(super) fn watched(img: &mut Image, overlay: &Overlay, ch: Ptr, tally: &mut Tally) {
    if let Err(e) = hit_stage(img, overlay, false, tally, |c| c.attempt(|c| notify_watchers(c, ch))) {
        tally.tick(&format!("deploy hook: {}", e.0));
    }
}

/// Records which traps the newly placed character `ch` sets off.
pub(super) fn placed(img: &mut Image, overlay: &Overlay, ch: Ptr, tally: &mut Tally) {
    let triggers: Vec<Ptr> = img.objs.iter().filter(|(_, o)| o.pool == TRIGGER && o.bytes.len() >= 0x2c && o.bytes[0x28] == 0)
        .map(|(a, _)| *a).collect();
    for t in triggers {
        if let Err(e) = hit_stage(img, overlay, false, tally, |c| c.attempt(|c| placement_check(c, t, ch))) {
            tally.tick(&format!("trap placement check: {}", e.0));
        }
    }
}

/// Ticks every trap on the image after the logic sub-step's object ticks; returns the characters built (pure): its
/// pulses and what the units it killed leave behind (`troops`: the avatar's levels of the released ones).
#[allow(clippy::too_many_arguments)]
pub fn run_traps(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, troops: &[(u32, i32)],
                 tally: &mut Tally) -> Vec<Ptr> {
    let mut born = Vec::new();
    for t in traps(img) {
        let mut head = Head::default();
        if let Err(e) = stage(img, overlay, |c| c.attempt(|c| trap_head(c, t)).map(|h| head = h)) {
            tally.tick(&format!("trap: {}", e.0));
            continue;
        }
        if let Some(p) = head.pulse {
            pulse(img, overlay, al,t, &p, tally, &mut born);
        }
        if !head.open {
            continue;
        }
        let mut due = false;
        if let Err(e) = stage(img, overlay, |c| c.attempt(|c| trap_clock(c, t)).map(|d| due = d)) {
            tally.tick(&format!("trap clock: {}", e.0));
            continue;
        }
        if !due {
            continue;
        }
        // The rest of the trap's effect runs whatever the hit did.
        let living = spawners(img, overlay);
        let mut throws = false;
        match hit_stage(img, overlay, true, tally, |c| c.attempt(|c| trap_hit(c, t)).map(|v| throws = v)) {
            Ok(hit) => {
                born.extend(run_deaths(img, &in_kill_order(&living, &hit.kills), None, overlay, al, tally));
                born.extend(build_spawns(img, hit.spawns, BornIn::Stage, overlay, al, troops, tally));
                born.extend(build_casts_deaths(img, hit.casts, al, overlay, tally));
            }
            Err(e) => tally.tick(&format!("trap hit: {}", e.0)),
        }
        if throws {
            if let Err(e) = hit_stage(img, overlay, true, tally, |c| c.attempt(|c| throw_all(c, t))) {
                tally.tick(&format!("trap throw: {}", e.0));
            }
        }
        if let Err(e) = stage(img, overlay, |c| c.attempt(|c| trap_after_hit(c, t))) {
            tally.tick(&format!("trap after hit: {}", e.0));
        }
    }
    born
}

/// What a hit leaves its caller to build.
struct Hit {
    casts: Vec<HitCast>,
    /// troops released by dying units, such as a Yeti's Yetimites
    spawns: Vec<(Ptr, Kid)>,
    kills: Vec<Ptr>,
}

/// Runs `stage` for a hit that happens outside the combat pass. With `births`, its projectiles and statuses are added.
fn hit_stage(img: &mut Image, overlay: &Overlay, births: bool, tally: &mut Tally,
             f: impl FnOnce(&mut BattleEnv) -> R<()>) -> R<Hit> {
    let (writes, born, slows, hit) = {
        let mut env = BattleEnv::new(Memory::new(img, overlay, None));
        env.hp_t = Some(img);
        env.births = births;
        env.hit_casts = births.then(Vec::new);
        let r = f(&mut env);
        tally.fallbacks(&std::mem::take(&mut env.fallbacks));
        r?;
        let hit = Hit { casts: env.hit_casts.take().unwrap_or_default(), spawns: std::mem::take(&mut env.spawns),
                        kills: std::mem::take(&mut env.kills) };
        (std::mem::take(&mut env.m.writes), std::mem::take(&mut env.born), std::mem::take(&mut env.slows), hit)
    };
    img.lay_all(&writes, SHADOW);
    add_births(img, born);
    if births {
        apply_slows(img, slows);
    }
    Ok(hit)
}

#[allow(clippy::too_many_arguments)]
fn pulse(img: &mut Image, overlay: &Overlay, al: &dyn BirthAlloc, trap: Ptr, p: &Pulse, tally: &mut Tally, born: &mut Vec<Ptr>) {
    let data = img.defs.keys().copied().find(|&a| def_gid(img, a) == Some(p.gid));
    let (Some(data), Some((level, mgr))) = (data, level_mgr(img)) else {
        tally.tick("trap pulse: no data head / level / ObjMgr");
        return;
    };
    let mut spot = None;
    if let Err(e) = stage(img, overlay, |c| pulse_spot(c, trap, data, p.left).map(|s| spot = s)) {
        tally.tick(&format!("trap pulse: {}", e.0));
        return;
    }
    let Some((x, y)) = spot else {
        tally.tick("trap pulse: no open subtile");
        return;
    };
    let Some(b) = al.object(img, overlay, Ask { pool: CHARACTER, data: p.gid }) else {
        tally.tick("trap pulse: no birth record");
        return;
    };
    let pl = Place { data, level, lvl: p.lvl, x, y, team: 1, release: true, th_pct: None };
    let after = |c: &mut super::env::BattleEnv| {
        start_leap(c, b.ch, PULSE_LEAP_MS)?;
        w32(c, b.ch + 0x144, PULSE_DELAY_MS)?;
        w8(c, b.ch + 0x18d, 1)
    };
    match build_troop(img, overlay, al,&b, &pl, mgr, after, born) {
        Ok(()) => tally.tick("trap pulse: built"),
        Err(e) => tally.tick(&format!("trap pulse: {}", e.0)),
    }
}
