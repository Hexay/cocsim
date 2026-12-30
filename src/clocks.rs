//! Plain clocks and counters advanced each tick: abilities, level frames, dead buildings, character age and death, and
//! trap checks.
use super::ability_boost::updates;
use super::area_hit::AreaCalls;
use super::boost_aura::{Boost, level_boost};
use super::building_death::death_blast;
use super::projectile_land::ProjCalls;
use super::death_damage::{attack_count_death, death_damage};
use super::char_ctor::clevel;
use super::death_spawn::EVOLVE;
use super::gear_auras;
use super::hero_save::find_egg;
use super::hit::{HP, in_battle};
use super::layout::{Building, Object};
use super::mem::{Mem, Ptr, R};
use super::target_tests::is_wall;
use super::object::{alive, combat_getter, hitpoint_getter, hp_0_test, modifier_lookup};
use super::vt::data_type;

pub fn ability_clocks(c: &mut impl Mem, owner: Ptr) -> R<()> {
    let comp = modifier_lookup(c, owner)?;
    if comp == 0 {
        return Ok(());
    }
    for ab in c.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")? {
        if ab != 0 && updates(c, ab)? {
            clock_step(c, ab)?;
        }
    }
    Ok(())
}

pub fn clock_step(c: &mut impl Mem, ab: Ptr) -> R<()> {
    let clock = c.i32(ab, 0xf0, "ability+0xf0 clock")?;
    c.set_i32(ab, 0xf0, clock.wrapping_add(16), "ability+0xf0 clock")?;
    if c.u8(ab, 0xca, "ability+0xca active")? != 0 {
        let on = c.i32(ab, 0xf4, "ability+0xf4 active clock")?;
        c.set_i32(ab, 0xf4, on.wrapping_add(16), "ability+0xf4 active clock")?;
    }
    Ok(())
}

/// The logic step counter advances once every fourth frame.
pub fn level_frame_clocks(c: &mut impl Mem, level: Ptr) -> R<()> {
    let n = c.i32(level, 0x248, "level+0x248 sub-steps")?;
    c.set_i32(level, 0x248, n.wrapping_add(1), "level+0x248 sub-steps")?;
    let t = c.i32(level, 0x60, "level+0x60 sub-step")?.wrapping_add(1);
    c.set_i32(level, 0x60, t, "level+0x60 sub-step")?;
    if t & 3 == 0 {
        let k = c.i32(level, 0x64, "level+0x64 logic tick")?;
        c.set_i32(level, 0x64, k.wrapping_add(1), "level+0x64 logic tick")?;
    }
    Ok(())
}

/// Counts down the stun timers of any game object. Ending a stun clears its effect handle.
pub fn game_object_tick(c: &mut impl Mem, o: Ptr) -> R<()> {
    let w = c.i32(o, 0x120, "obj+0x120 timer")?;
    for off in [0x118, 0x110] {
        let v = c.i32(o, off, "obj countdown")?;
        if v > 0 {
            c.set_i32(o, off, v - 1, "obj+0x118 stun / +0x110")?;
        }
        if off == 0x118 && v == 1 && c.ptr(o, 0x100, "obj+0x100 stun effect")? != 0 {
            c.write(o + 0x100, 8, 0, "obj+0x100 stun effect")?;
        }
    }
    if w > 0 {
        c.set_i32(o, 0x120, w.max(64) - 64, "obj+0x120 timer")?;
        if w <= 64 && is_wall(c, o)? {
            c.reprice_wall(o)?;
        }
    }
    Ok(())
}

/// Whether `building_clocks` would change nothing: the building stands and no timer of it runs.
pub fn building_idle(c: &impl Mem, b: Ptr) -> bool {
    let (Some(o), Some(own)) = (c.view::<Object>(b), c.view::<Building>(b)) else { return false };
    o.stun() <= 0 && o.invisible() <= 0 && o.timer() <= 0 && own.wall_timer() <= 0 && alive(c, b) == Some(true)
}

/// A dead building runs its death timer and death blast. The wall tile is re-priced when the other timer runs out.
pub fn building_clocks(c: &mut impl ProjCalls, b: Ptr) -> R<()> {
    game_object_tick(c, b)?;
    let w = c.i32(b, 0x160, "bld+0x160 timer")?;
    if w > 0 {
        c.set_i32(b, 0x160, w.max(64) - 64, "bld+0x160 timer")?;
        if w <= 64 {
            c.reprice_wall(b)?;
        }
    }
    let level = c.ptr(b, 8, "obj+0x8 level")?;
    if !in_battle(c, level)? || hp_0_test(c, b)? {
        return Ok(());
    }
    let v = c.i32(b, 0x1a0, "bld+0x1a0 dead ms")?;
    c.set_i32(b, 0x1a0, v.wrapping_add(64), "bld+0x1a0 dead ms")?;
    death_blast(c, b, v)?;
    gear_auras::clear(c, b)
}

/// Advances a character's age and waits while alive, or its death timer and death damage once dead.
pub fn character_clocks(c: &mut impl ProjCalls, ch: Ptr) -> R<()> {
    game_object_tick(c, ch)?;
    age_or_death(c, ch)?;
    character_lifetime(c, ch)
}

/// Counts down a timed character's lifetime and marks it for removal when it runs out.
pub fn character_lifetime(c: &mut impl Mem, ch: Ptr) -> R<()> {
    if c.u8(ch, 0x18f, "char+0x18f timed")? == 0
        || (c.u8(ch, 0x194, "char+0x194 emerging")? != 0 && c.u8(ch, 0x195, "char+0x195")? == 0) {
        return Ok(());
    }
    let left = c.i32(ch, 0x1d0, "char+0x1d0 lifetime")?;
    c.set_i32(ch, 0x1d0, left.wrapping_sub(1), "char+0x1d0 lifetime")?;
    if left >= 1 || hitpoint_getter(c, ch)? == 0 {
        return Ok(());
    }
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    let show = c.def_word(data, 0x1a4, "CharacterData +0x1a4 DeathShowTimeMS")? as i32;
    c.set_i32(ch, 0x130, show.wrapping_add(1), "char+0x130 dead ms")
}

fn age_or_death(c: &mut impl ProjCalls, ch: Ptr) -> R<()> {
    if hp_0_test(c, ch)? {
        if c.u8(ch, 0x1a5, "char+0x1a5 hatch pending")? != 0 {
            c.write(ch + 0x1a5, 1, 0, "char+0x1a5 hatch pending")?;
            let egg = find_egg(c, ch)?;
            if egg != 0 {
                let ec = combat_getter(c, egg)?;
                c.phoenix_hatch(ec)?;
            }
        }
        let v = c.i32(ch, 0x134, "char+0x134 age")?;
        c.set_i32(ch, 0x134, v.wrapping_add(64), "char+0x134 age")?;
        attack_count_death(c, ch)?;
        let land = c.i32(ch, 0x144, "char+0x144 deploy delay")?.max(64) - 64;
        let idle = c.i32(ch, 0x148, "char+0x148 spawn idle")?.max(64) - 64;
        c.set_i32(ch, 0x144, land, "char+0x144 deploy delay")?;
        c.set_i32(ch, 0x148, idle, "char+0x148 spawn idle")?;
        if land == 0 && c.u8(ch, 0x18d, "char+0x18d spawn idle pending")? != 0 {
            return spawn_idle_start(c, ch);
        }
        bunker_drain(c, ch, land, idle)?;
        return evolve_clock(c, ch);
    }
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    if !matches!(data_type(c, data)?, 0x1b | 0x48) {
        let v = c.i32(ch, 0x130, "char+0x130 dead ms")?;
        c.set_i32(ch, 0x130, v.wrapping_add(64), "char+0x130 dead ms")?;
        death_damage(c, ch, v)?;
    }
    c.set_i32(ch, 0x144, 0, "char+0x144 deploy delay")?;
    c.set_i32(ch, 0x148, 0, "char+0x148 spawn idle")?;
    gear_auras::teardown(c, ch)?;
    super::character_death::revive_tick(c, ch)
}

/// A landed, idle bunker troop starts losing hit points, a fixed share each logic step.
fn bunker_drain(c: &mut impl AreaCalls, ch: Ptr, land: i32, idle: i32) -> R<()> {
    if land >= 1 || idle >= 1 {
        return Ok(());
    }
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    if c.def_word(data, 0x134, "CharacterData+0x134 has BunkerTroops")? as u8 == 0 {
        return Ok(());
    }
    let over = c.def_word(data, 0x138, "CharacterData+0x138 BunkerDegenerationTime")? as i32;
    let hp = hitpoint_getter(c, ch)?;
    if over < 1 || hp == 0 || c.i32(hp, 0x114, "hp+0x114 decay per tick")? >= 1 {
        return Ok(());
    }
    let per = c.hp_i32(hp, HP, "hp+0x20 hp")? / (over / 64).max(1);
    c.set_i32(hp, 0x114, per, "hp+0x114 decay per tick")
}

/// An evolving character evolves after its evolve time, or once it has dealt enough damage.
fn evolve_clock(c: &mut impl AreaCalls, ch: Ptr) -> R<()> {
    if c.u8(ch, 0x194, "char+0x194 emerging")? != 0 {
        return Ok(());
    }
    let (data, lvl) = (c.ptr(ch, 0x18, "obj+0x18 data")?, c.i32(ch, 0x140, "char+0x140 level")?);
    if clevel(c, data, EVOLVE, lvl, "CharacterData+0x330 EvolveToCharacter")? == 0 {
        return Ok(());
    }
    let t = c.i32(ch, 0x138, "char+0x138 evolve clock")?.wrapping_add(64);
    c.set_i32(ch, 0x138, t, "char+0x138 evolve clock")?;
    let dealt = clevel(c, data, 0x350, lvl, "CharacterData+0x350 EvolveOnDamageDealt")? as i32;
    let due = if dealt > 0 {
        c.i32(ch, 0x1d8, "char+0x1d8 damage dealt")? >= dealt
    } else {
        let after = clevel(c, data, 0x360, lvl, "CharacterData+0x360 EvolveTime")? as i32;
        after >= 1 && t >= after
    };
    if due { c.evolve(ch) } else { Ok(()) }
}

/// When the deploy delay ends, a character that is not emerging starts its spawn idle time.
fn spawn_idle_start(c: &mut impl ProjCalls, ch: Ptr) -> R<()> {
    let held = c.u8(ch, 0x14c, "char+0x14c held")? != 0;
    if c.u8(ch, 0x194, "char+0x194 emerging")? == 0 {
        let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
        let idle = c.def_word(data, 0x240, "CharacterData+0x240 SpawnIdle")? as i32;
        c.set_i32(ch, 0x148, idle.max(10), "char+0x148 spawn idle")?;
        let mods = if held { modifier_lookup(c, ch)? } else { 0 };
        if mods != 0 {
            super::give_ability::refresh_all(c, mods)?;
        }
    }
    if held {
        c.write(ch + 0x14c, 1, 0, "char+0x14c held")?;
    }
    c.write(ch + 0x194, 2, 0, "char+0x194 emerging")?;
    c.write(ch + 0x18d, 1, 0, "char+0x18d spawn idle pending")?;
    recall_boost(c, ch)
}

/// A recalled hero gets its pending speed boost.
fn recall_boost(c: &mut impl ProjCalls, ch: Ptr) -> R<()> {
    let speed = c.i32(ch, 0x19c, "char+0x19c recall speed boost")?;
    if speed < 1 {
        return Ok(());
    }
    let ms = c.i32(ch, 0x1a0, "char+0x1a0 recall boost ms")?;
    let b = Boost { speed, speed2: speed >> 1, damage: 0, attack_speed: 0, ticks: ms / 16, linked: false, mov_slot: 1,
                    slot: 0 };
    level_boost(c, ch, &b)?;
    c.write(ch + 0x19c, 8, 0, "char+0x19c / +0x1a0 recall boost")
}

/// Staggers trap scans by object id. Returns whether the trigger scans this tick.
pub fn trigger_phase(c: &mut impl Mem, trig: Ptr) -> R<bool> {
    if c.u8(trig, 0x28, "trigger+0x28")? != 0 {
        return Ok(false);
    }
    let owner = c.ptr(trig, 8, "trigger+0x8 owner")?;
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    if !in_battle(c, level)? {
        return Ok(false);
    }
    let mode = c.ptr(level, 0x58, "level+0x58 state")?;
    if c.i32(mode, 0x64, "level state+0x64")? >= 0 {
        return Ok(false);
    }
    let period = c.i32(trig, 0x14, "trigger+0x14 period")?;
    if period <= 0 {
        return Ok(true);
    }
    let mut phase = c.i32(trig, 0x18, "trigger+0x18 phase")?;
    if phase == -1 {
        let gid = c.i32(owner, 0x30, "obj+0x30 gid")?;
        if gid == 0 {
            return Ok(false);
        }
        phase = gid.wrapping_rem(period);
    }
    phase = phase.wrapping_add(1);
    let due = phase.wrapping_rem(period) == 0;
    c.set_i32(trig, 0x18, if due { 0 } else { phase }, "trigger+0x18 phase")?;
    Ok(due)
}
