//! The player's hero and unit ability commands. Ability branches not yet supported stop with `missing`.
use super::ability::data_has_property;
use super::ability_activate::{gear_heal, lv_i32, lv_u8, lv_word};
use super::ability_arrow::ArrowCalls;
use super::ability_deactivate::deactivate;
use super::ability_update::{below_max, cooldown_left, may_activate, update};
use super::mem::{Mem, Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, hp_0_test, modifier_lookup};
use super::target_tests::is_hero;

fn abilities(c: &mut impl Mem, comp: Ptr) -> R<Vec<Ptr>> {
    c.ptr_list(comp, 0x18, 0x24, "abilities+0x18 list")
}

fn flag_168(c: &mut impl Mem, ab: Ptr) -> R<bool> {
    Ok(lv_word(c, ab, 0x168, Some(0))? != 0)
}

fn shown(c: &mut impl Mem, comp: Ptr) -> R<Ptr> {
    let (mut best, mut v) = (0, -1);
    for ab in abilities(c, comp)? {
        let ok = below_max(c, ab)? && flag_168(c, ab)?;
        if c.i32(ab, 0x114, "ability+0x114")? != 0 && ok {
            let left = cooldown_left(c, ab)?;
            if left >= 1 && left > v {
                (best, v) = (ab, left);
            }
        }
    }
    if best != 0 {
        return Ok(best);
    }
    for ab in abilities(c, comp)? {
        if below_max(c, ab)? && flag_168(c, ab)? && v < lv_i32(c, ab, 0x2b8)? {
            v = if c.i32(ab, 0x114, "ability+0x114")? == 0 { 0 } else { cooldown_left(c, ab)?.max(0) };
            best = ab;
        }
    }
    Ok(best)
}

/// Returns "ran", or why the command did nothing.
pub fn hero_ability_command(c: &mut impl ArrowCalls, ch: Ptr) -> R<&'static str> {
    if !is_hero(c, ch)? || c.u8(ch, 0x18f, "char+0x18f")? != 0 || !hp_0_test(c, ch)? {
        return Ok("declined: not a live hero");
    }
    if c.u8(ch, 0x194, "char+0x194")? != 0 && c.u8(ch, 0x195, "char+0x195")? == 0 {
        return Ok("declined: emerging");
    }
    let hp = hitpoint_getter(c, ch)?;
    if c.i32(hp, 0x14, "hp+0x14 team")? != 0 {        return Ok("declined: hitpoint +0x14");
    }
    if c.i32(ch, 0x144, "char+0x144 deploy delay")? >= 1 || c.i32(ch, 0x148, "char+0x148 spawn idle")? >= 1 {
        return missing("unsupported ability during deploy delay / spawn idle");
    }
    command(c, ch)
}

fn command(c: &mut impl ArrowCalls, ch: Ptr) -> R<&'static str> {
    let comp = modifier_lookup(c, ch)?;
    if comp == 0 {
        return Ok("declined: no ability component");
    }
    let ab = shown(c, comp)?;
    if ab == 0 {
        return Ok("declined: no shown ability");
    }
    let mut wait = false;
    for a in abilities(c, comp)? {
        let d = c.ptr(a, 0x18, "ability+0x18 data")?;
        if data_has_property(c, d, 0x2a)? && c.i32(a, 0x114, "ability+0x114")? < lv_i32(c, a, 0x158)? {
            wait = true;
            break;
        }
    }
    let combat = combat_getter(c, ch)?;
    if combat != 0 {
        wait &= c.ptr(combat, 0x28, "combat+0x28 target")? == 0;
    }
    if wait && c.i32(ch, 0x134, "char+0x134 age")? < 0x80 {
        return Ok("declined: projectile ability, no target, age < 128");
    }
    let ready = c.i32(ab, 0x114, "ability+0x114")? == 0 || (cooldown_left(c, ab)?.max(0) as u32) < 0x43;
    let mut any_168 = false;
    let mut rearm = false;
    for a in abilities(c, comp)? {
        any_168 |= below_max(c, a)? && flag_168(c, a)?;
        if c.u8(a, 0xca, "ability+0xca")? != 0 && lv_u8(c, a, 0x230)? != 0 {
            rearm |= c.i32(a, 0x114, "ability+0x114")? == 0 || cooldown_left(c, a)? < 1;
        }
    }
    if rearm {
        return missing("unsupported re-press of an active ability");
    }
    if !ready {
        return Ok("declined: cooldown");
    }
    if !any_168 {
        return Ok("declined: no level +0x168 ability");
    }
    if c.u8(ab, 0xca, "ability+0xca")? != 0 && lv_u8(c, ab, 0x238)? != 0 {
        return Ok("declined: active (+0x238)");
    }
    // The charge ratio is only needed for one activation test and is zeroed afterwards.
    for a in abilities(c, comp)? {
        if c.i32(a, 0x144, "ability+0x144 conditions")? >> 3 & 1 != 0 {
            return missing("unsupported char+0x170 (condition 3)");
        }
    }
    for a in abilities(c, comp)? {
        player_input(c, a)?;
    }
    c.write(ch + 0x170, 8, 0, "char+0x170")?;
    for a in abilities(c, comp)? {
        if c.u8(a, 0xc9, "ability+0xc9")? == 0 && lv_u8(c, a, 0x168)? == 0 && c.get_type(ch)? == 1 {
            c.write(a + 0xc9, 1, 1, "ability+0xc9")?;
            let lv = c.ptr(a, 0x10, "ability+0x10 level data")?;
            gear_heal(c, ch, lv)?;
        }
    }
    Ok("ran")
}

fn player_input(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    let now = c.i32(ab, 0xf0, "ability+0xf0 clock")?;
    c.set_i32(ab, 0xe8, now, "ability+0xe8 input at")?;
    if lv_u8(c, ab, 0x1b8)? != 0 && may_activate(c, ab)? && c.u8(ab, 0xca, "ability+0xca active")? != 0 {
        deactivate(c, ab)?;
    }
    update(c, ab)
}

/// Activates the abilities of one unit, unless it is an enemy, dead or underground. A siege machine with self destruct
/// dies this way. Returns whether it ran.
pub fn unit_ability_command(c: &mut impl ArrowCalls, ch: Ptr) -> R<bool> {
    let hp = hitpoint_getter(c, ch)?;
    if hp == 0 || c.i32(hp, 0x14, "hitpoint+0x14 team")? != 0 || !hp_0_test(c, ch)?
        || (c.u8(ch, 0x194, "char+0x194 burrowed")? != 0 && c.u8(ch, 0x195, "char+0x195")? == 0)
    {
        return Ok(false);
    }
    let comp = modifier_lookup(c, ch)?;
    if comp != 0 {
        for ab in abilities(c, comp)? {
            player_input(c, ab)?;
        }
    }
    Ok(true)
}
