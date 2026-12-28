//! Death effects for a carried master, a hero's revive clock and the Town Hall flag in the battle log.
use super::mem::{Mem, Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter};
use super::recall_redeploy::set_position;
use super::spell_recall::is_pet;
use super::strike::hall_class;
use super::target_tests::is_hero;

/// PetData +0x478 CarriesMaster
const CARRIES_MASTER: u64 = 0x478;
const GAME_MODE_WAR: i32 = 5;

pub trait OpenSpot: Mem {
    fn open_spot(&mut self, x: i32, y: i32, r: i32) -> R<Option<(i32, i32)>>;
}

/// A dying pet that carries its master sets the master down on the nearest open spot.
pub fn carried_master_drop(c: &mut impl OpenSpot, pet: Ptr) -> R<()> {
    if !is_pet(c, pet)? {
        return Ok(());
    }
    let combat = combat_getter(c, pet)?;
    if combat == 0 {
        return Ok(());
    }
    let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
    let data = c.ptr(pet, 0x18, "obj+0x18 data")?;
    if master == 0 || c.def_word(data, CARRIES_MASTER, "PetData +0x478 CarriesMaster")? == 0 {
        return Ok(());
    }
    let active = c.get_type(master)? != 1
        || c.i32(master, 0x144, "char+0x144 deploy delay")? < 1 && c.i32(master, 0x148, "char+0x148 spawn idle")? < 1;
    let recalled = c.u8(master, 0x194, "char+0x194 held")? != 0 && c.u8(master, 0x195, "char+0x195 released")? == 0;
    if active || recalled {
        return Ok(());
    }
    let (x, y) = (c.i32(pet, 0x20, "char+0x20 x")?, c.i32(pet, 0x24, "char+0x24 y")?);
    if let Some((sx, sy)) = c.open_spot(x, y, 0x600)? {
        set_position(c, master, sx, sy)?;
    }
    c.set_i32(master, 0x144, 0, "char+0x144 deploy delay")
}

/// Assumed: the automatic hero respawn delay is 0, since war heroes do not respawn.
pub fn revive_clock(c: &mut impl Mem, ch: Ptr) -> R<()> {
    if !is_hero(c, ch)? || c.u8(ch, 0x18f, "char+0x18f timed")? != 0 {
        return Ok(());
    }
    let level = c.ptr(ch, 8, "obj+0x8 level")?;
    let mode = c.ptr(level, 0x58, "level+0x58 game mode")?;
    let cfg = c.ptr(mode, 0x28, "game mode+0x28 configuration")?;
    if cfg == 0 {
        return Ok(());
    }
    let secs = c.i32(cfg, 0x70, "configuration+0x70 AutoRespawnHeroesSeconds")?;
    if secs < 1 {
        return Ok(());
    }
    let hp = hitpoint_getter(c, ch)?;
    if c.i32(hp, 0x14, "hp+0x14 team")? != 0 {
        return Ok(());
    }
    c.set_i32(ch, 0x13c, ((secs as i64 * 1000) >> 6) as i32, "char+0x13c revive clock")
}

/// Reaching 0 revives at full health.
pub fn revive_tick(c: &mut impl Mem, ch: Ptr) -> R<()> {
    let left = c.i32(ch, 0x13c, "char+0x13c revive clock")?;
    if left < 1 {
        return Ok(());
    }
    c.set_i32(ch, 0x13c, left - 1, "char+0x13c revive clock")?;
    if left == 1 {
        return missing("unsupported revive of a dead hero (char +0x13c)");
    }
    Ok(())
}

/// Destroying a Town Hall or Builder Hall sets the battle log flag that stars are counted from.
pub fn town_hall_destroyed(c: &mut impl Mem, b: Ptr) -> R<()> {
    let data = c.ptr(b, 0x18, "obj+0x18 data")?;
    if !hall_class(c, data)? {
        return Ok(());
    }
    let level = c.ptr(b, 8, "obj+0x8 level")?;
    let log = c.ptr(level, 0x40, "level+0x40 battle log")?;
    c.write(log + 0x1e1, 1, 1, "battle log+0x1e1 TH destroyed")?;
    let mode = c.ptr(level, 0x58, "level+0x58 game mode")?;
    if c.i32(mode, 0, "game mode state")? != GAME_MODE_WAR {
        return missing("unsupported star time bonus / home-attack tail (game mode not 5)");
    }
    Ok(())
}
