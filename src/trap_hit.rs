//! The hit of a triggered trap: area damage, slow, single target, projectile or spell, by trap type. The eject branch is
//! not handled.
use super::ability_arrow::ArrowCalls;
use super::area_hit::{Area, AreaCalls, area_hit};
use super::boost_aura::{Boost, area_boost};
use super::hit_spell::{After, HitCast};
use super::mem::{Ptr, R, missing};
use super::trap_shots::trap_shots;
use super::trap_single::{TrapCalls, single_target};
use super::trap_tick::centre;

const DAMAGE: u64 = 0x1d0;
const DAMAGE_RADIUS: u64 = 0x1d8;
const AIR_TRIGGER: u64 = 0x1c8;
const GROUND_TRIGGER: u64 = 0x1c9;
const EJECT_VICTIMS: u64 = 0x1fe;
const PREFERRED: u64 = 0x1f0;
const DURATION: u64 = 0x160;
const SPEED_MOD: u64 = 0x210;
const DAMAGE_MOD: u64 = 0x214;
const SPELL: u64 = 0x228;
const PROJECTILE: u64 = 0x270;
const PUSHBACK: u64 = 0x288;
const PUSH_TIME: u64 = 0x28c;
const PUSH_LIMIT: u64 = 0x290;
const SPAWN_GROUND: u64 = 0x298;
const SPAWN_AIR: u64 = 0x2a0;
const RADIAL_THROW: u64 = 0x2b4;
const ALT_MODE: u64 = 0x2c6;
const HERO_PCT: u64 = 0x2d0;

fn word(c: &mut impl AreaCalls, d: Ptr, off: u64, tl: i32, what: &str) -> R<i32> {
    Ok(c.level_word(d, off, tl, what)? as i32)
}

/// True means `throw_all` comes next, after the caller has spawned what the victims leave behind, since that gets
/// thrown too.
pub fn trap_hit(c: &mut (impl TrapCalls + ArrowCalls), trap: Ptr) -> R<bool> {
    let d = c.ptr(trap, 0x18, "trap+0x18 data")?;
    let tl = c.i32(trap, 0x140, "trap+0x140 level")?;
    // Both pointers are served as GlobalIDs.
    let projectile = word(c, d, PROJECTILE, tl, "TrapData+0x270 Projectile")?;
    let spell = c.def_word(d, SPELL, "TrapData+0x228 Spell")? as u32;
    let branch = if spell != 0 {
        return cast(c, trap, spell, tl).map(|()| false);
    } else if projectile != 0 {
        return trap_shots(c, trap, d, tl, projectile as u32).map(|()| false);
    } else if c.def_word(d, DAMAGE_MOD, "TrapData+0x214 DamageMod")? != 0 {
        return slow(c, trap, d, tl).map(|()| false);
    } else if c.def_word(d, EJECT_VICTIMS, "TrapData+0x1fe EjectVictims")? != 0 {
        "trap eject"
    } else if word(c, d, DAMAGE_RADIUS, tl, "TrapData+0x1d8 DamageRadius")? == 0 {
        return single_target(c, trap, d, tl).map(|()| false);
    } else {
        return area(c, trap, d, tl);
    };
    missing(format!("unsupported trap hit: {branch}"))
}

/// The Spell (Tornado Trap) at the trap's level on its centre, for the defending team.
fn cast(c: &mut impl ArrowCalls, trap: Ptr, gid: u32, lvl: i32) -> R<()> {
    let (x, y) = centre(c, trap)?;
    let level = c.ptr(trap, 8, "obj+0x8 level")?;
    let (w28, w2c) = (c.i32(trap, 0x28, "obj+0x28")?, c.i32(trap, 0x2c, "obj+0x2c village type")?);
    let data = c.spell_data(gid);
    c.cast_hit_spell(HitCast { data, level, lvl, w28, w2c, x, y, words: vec![(0x150, 4, 1)], after: After::Nothing })
}

/// Slows and weakens the attackers in the radius (`DamageMod` is negative).
fn slow(c: &mut (impl TrapCalls + ArrowCalls), trap: Ptr, d: Ptr, tl: i32) -> R<()> {
    let speed = -(c.def_word(d, SPEED_MOD, "TrapData+0x210 SpeedMod")? as i32);
    let b = Boost {
        speed, speed2: speed, damage: c.def_word(d, DAMAGE_MOD, "TrapData+0x214 DamageMod")? as i32, attack_speed: 0,
        ticks: word(c, d, DURATION, tl, "TrapData+0x160 DurationMS")? / 16, linked: false, mov_slot: 4, slot: -1,
    };
    let (at, r) = (centre(c, trap)?, word(c, d, DAMAGE_RADIUS, tl, "TrapData+0x1d8 DamageRadius")?);
    area_boost(c, trap, at, r, &b, 0, 0, 0, 0)
}

/// Layer 2 for air-and-ground traps, else 1 unless an alt-mode trap picks it by its mode bytes.
fn area(c: &mut impl TrapCalls, trap: Ptr, d: Ptr, tl: i32) -> R<bool> {
    let both = word(c, d, AIR_TRIGGER, tl, "TrapData+0x1c8 AirTrigger")? != 0
        && word(c, d, GROUND_TRIGGER, tl, "TrapData+0x1c9 GroundTrigger")? != 0;
    let spawns = c.def_word(d, SPAWN_AIR, "TrapData+0x2a0 SpawnedCharAir")? != 0
        && c.def_word(d, SPAWN_GROUND, "TrapData+0x298 SpawnedCharGround")? != 0;
    if !both && (spawns || word(c, d, ALT_MODE, tl, "TrapData+0x2c6 HasAltMode")? != 0) {
        return missing("unsupported alt-mode trap layer (trap +0x1c8)");
    }
    if word(c, d, PREFERRED, tl, "TrapData+0x1f0 PreferredTarget")? != 0 {
        return missing("unsupported trap PreferredTarget class");
    }
    let (x, y) = centre(c, trap)?;
    let a = Area {
        src_gid: 0, x, y,
        radius: word(c, d, DAMAGE_RADIUS, tl, "TrapData+0x1d8 DamageRadius")?,
        damage: word(c, d, DAMAGE, tl, "TrapData+0x1d0 Damage")?, class: 0, class_pct: 0, team: 1,
        layer: if both { 2 } else { 1 }, mask: 0, push: word(c, d, PUSHBACK, tl, "TrapData+0x288 Pushback")?,
        push_time: word(c, d, PUSH_TIME, tl, "TrapData+0x28c PushbackTime")?,
        push_limit: word(c, d, PUSH_LIMIT, tl, "TrapData+0x290 PushbackHousingLimit")?,
        hero_pct: word(c, d, HERO_PCT, tl, "TrapData+0x2d0 hero multiplier")?, src: trap, wall_pct: 100, slow: 0,
        cone: 0, aim: 0, reflect: true, hide_vfx: false,
    };
    area_hit(c, &a)?;
    Ok(word(c, d, RADIAL_THROW, tl, "TrapData+0x2b4 RadialThrowDistance")? > 0)
}
