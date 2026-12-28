//! Gives an ability to every character gathered by a spell. Re-giving an active ability restarts it.
use super::extra_health::chars_within;
use super::hit::HP;
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::projectile_land::ProjCalls;
use super::spell_status::prop_5f;
use super::target_class::target_class;
use super::target_tests::dashing;

/// Only living, non-dashing, mobile combatants of `team` outside `mask` receive it. A `source` of 0 means no casting
/// object.
#[allow(clippy::too_many_arguments)]
pub fn give_special_ability(c: &mut impl ProjCalls, source: Ptr, at: (i32, i32), r: i32, gid: u32, lvl: i32,
                            team: i32, mask: u32) -> R<()> {
    if gid == 0 || lvl < 0 {
        return Ok(());
    }
    let other_team = source == 0 || c.get_type(source)? != 7 || c.i32(source, 0x150, "spell+0x150 team")? != team;
    for ch in chars_within(c, at, r, 0)? {
        let (combat, hp) = (combat_getter(c, ch)?, hitpoint_getter(c, ch)?);
        if combat == 0 || hp == 0 || c.hp_i32(hp, HP, "hp+0x20 hp")? == 0 || c.i32(hp, 0x14, "hp+0x14 team")? != team
            || movement_getter(c, ch)? == 0 {
            continue;
        }
        if (!other_team && prop_5f(c, ch)?) || dashing(c, ch)? || target_class(c, ch)? & mask != 0 {
            continue;
        }
        let mods = modifier_lookup(c, ch)?;
        let held = if mods == 0 { None } else { find(c, mods, gid, lvl)? };
        match held {
            Some(ab) if c.u8(ab, 0xca, "ability+0xca active")? != 0 => refresh(c, ab)?,
            _ => c.give_ability(ch, gid, lvl, held.is_some())?,
        }
    }
    Ok(())
}

/// Finds an ability with the same data id and level.
fn find(c: &mut impl ProjCalls, mods: Ptr, gid: u32, lvl: i32) -> R<Option<Ptr>> {
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        let data = c.ptr(ab, 0x10, "ability+0x10 data")?;
        if c.data_gid(data) == gid && c.i32(ab, 0x58, "ability+0x58 level")? == lvl {
            return Ok(Some(ab));
        }
    }
    Ok(None)
}

/// Restarts the clocks of active abilities when a held spawn with its own abilities lands.
pub fn refresh_all(c: &mut impl Mem, mods: Ptr) -> R<()> {
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if c.u8(ab, 0xca, "ability+0xca active")? != 0 {
            refresh(c, ab)?;
        }
    }
    Ok(())
}

fn refresh(c: &mut impl Mem, ab: Ptr) -> R<()> {
    if c.i32(ab, 0x100, "ability+0x100")? >= 0 {
        let v = c.i32(ab, 0xf0, "ability+0xf0 clock")?;
        c.set_i32(ab, 0x100, v, "ability+0x100")?;
    }
    Ok(())
}
