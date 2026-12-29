//! Revealing hidden buildings, and the forced retargeting of attackers in range when one appears.
use super::area_hit::{AreaCalls, targetable};
use super::bucket::prefers;
use super::forced_drop::forced_drop;
use super::hit::in_battle;
use super::layout::Building;
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, hitpoint_getter, hp_0_test};
use super::price::d2;
use super::range::attack_range;
use super::step::TARGET;
use super::tick_calls::TickCalls;
use super::vt::{flies, x, y};

const HIDDEN: u64 = 0x167;

fn pos(c: &mut impl TickCalls, o: Ptr) -> R<(i32, i32)> {
    Ok((c.i32(o, 0x20, "obj+0x20 x")?, c.i32(o, 0x24, "obj+0x24 y")?))
}

fn unhide(c: &mut impl TickCalls, b: Ptr) -> R<()> {
    c.write(b + HIDDEN, 1, 0, "bld+0x167 hidden")?;
    c.write(b + 0x171, 1, 0, "bld+0x171")
}

/// Whether the building is in sight, which leaves `reveal_tick` nothing to do.
pub fn shown(c: &impl Mem, b: Ptr) -> bool {
    c.view::<Building>(b).is_some_and(|b| b.hidden() == 0)
}

/// Runs during battle while the building is still hidden.
pub fn reveal_tick(c: &mut (impl TickCalls + AreaCalls), b: Ptr) -> R<()> {
    let level = c.ptr(b, 8, "obj+0x8 level")?;
    if c.u8(b, HIDDEN, "bld+0x167 hidden")? == 0 || !in_battle(c, level)? {
        return Ok(());
    }
    reveal_check(c, b, level)
}

fn reveal_check(c: &mut (impl TickCalls + AreaCalls), b: Ptr, level: Ptr) -> R<()> {
    // The level clock has already advanced here, so 1 is taken off to match the game's tick.
    let tick = c.i32(level, 0x60, "level+0x60 tick")?.wrapping_sub(1);
    if tick < 0 || (tick as u32 >> 2) & 7 != 0 || invisible(c, b)? {
        return Ok(());
    }
    // FrozenTeslasBecomeVisible is absent from DynamicFeatureFlags (globals.json): a frozen Tesla stays hidden
    if c.frozen(b)? {
        return Ok(());
    }
    if c.ptr(b, 0x140, "bld+0x140")? != 0 || c.i32(b, 0x1ac, "bld+0x1ac")? > 0 || component_held(c, b)? {
        unhide(c, b)?;
    }
    let log = c.ptr(level, 0x40, "level+0x40 battle log")?;
    if c.i32(log, 0x1f8, "battle log+0x1f8 destruction %")? <= c.global_i32(0x238)? && !triggered(c, b)? {
        return Ok(());
    }
    unhide(c, b)?;
    let combat = combat_getter(c, b)?;
    if combat != 0 { forced_re_pick(c, combat) } else { Ok(()) }
}

/// True when the building is under an invisibility effect with time left.
fn invisible(c: &mut impl TickCalls, b: Ptr) -> R<bool> {
    if c.i32(b, 0x110, "obj+0x110 invisible").unwrap_or(0) < 1 {
        return Ok(false);
    }
    let hp = hitpoint_getter(c, b)?;
    if hp == 0 || !c.reduced(hp)? || c.ptr(b, 0x108, "obj+0x108 status")? == 0 {
        return Ok(false);
    }
    Ok(c.slow_remaining(b)? > 0)
}

fn component_held(c: &mut impl TickCalls, b: Ptr) -> R<bool> {
    let comp = c.ptr(b, 0xc0, "obj+0xc0 component")?;
    if comp == 0 || c.u8(b, 0x36, "obj+0x36 component bits")? >> 1 & 1 == 0 {
        return Ok(false);
    }
    Ok(c.ptr(comp, 0x30, "component+0x30")? != 0 || c.i32(comp, 0x24, "component+0x24")? >= 0)
}

/// True when a live enemy character within the trigger radius can be seen. Burrowed units and pets do not count.
fn triggered(c: &mut (impl TickCalls + AreaCalls), b: Ptr) -> R<bool> {
    let data = c.ptr(b, 0x18, "obj+0x18 data")?;
    let r = c.def_word(data, 0xb0, "BuildingData+0xb0 TriggerRadius")? as i32;
    let centre = (x(c, b)?, y(c, b)?);
    let bhp = hitpoint_getter(c, b)?;
    let own = c.i32(bhp, 0x14, "hitpoint+0x14 team")?;
    for u in super::grid::characters(c, centre, r)? {
        let hp = hitpoint_getter(c, u)?;
        if hp != 0 && c.i32(hp, 0x14, "hitpoint+0x14 team")? == own || !hp_0_test(c, u)? {
            continue;
        }
        let uc = combat_getter(c, u)?;
        if uc != 0 && (c.i32(uc, 0x278, "combat+0x278")? > 0 || c.ptr(uc, 0x4a0, "combat+0x4a0")? != 0) {
            continue;
        }
        return Ok(true);
    }
    Ok(false)
}

/// Attackers in range of the revealed defense, or preferring it, drop their targets unless busy or their current target
/// ranks higher or, for flyers, is nearer.
pub fn forced_re_pick(c: &mut (impl TickCalls + AreaCalls), tc: Ptr) -> R<()> {
    let range = attack_range(c, tc, None, false)?;
    let def = c.ptr(tc, 8, "combat+0x8 owner")?;
    for u in c.area_objects(true)? {
        let hp = hitpoint_getter(c, u)?;
        if hp == 0 || c.i32(hp, 0x14, "hitpoint+0x14 team")? != 0 {
            continue;
        }
        let uc = combat_getter(c, u)?;
        if uc == 0 {
            continue;
        }
        let pref = prefers(c, uc, def)?;
        let aim = (x(c, def)?, y(c, def)?);
        set_aim(c, tc, aim)?;
        let upos = pos(c, u)?;
        let d = d2(aim, upos);
        if !pref && d >= range.wrapping_mul(range) {
            continue;
        }
        let t = c.ptr(uc, TARGET, "combat+0x28 target")?;
        let drop = if t == 0 {
            targetable(c, u)?
        } else if c.ptr(uc, 0x4b0, "combat+0x4b0")? != 0 || c.u8(uc, 0x4b8, "combat+0x4b8")? != 0
            || c.ptr(uc, 0x4c0, "combat+0x4c0")? != 0
        {
            false
        } else {
            let tp = prefers(c, uc, t)?;
            if !tp && pref {
                true
            } else if pref != tp || c.u8(uc, 0x280, "combat+0x280 attacking")? != 0 {
                false
            } else if flies(c, u)? {
                let at = (x(c, t)?, y(c, t)?);
                set_aim(c, tc, at)?;
                d2(at, upos) > d
            } else {
                true
            }
        };
        if drop {
            let wait = c.global_i32(0x66c)?;
            forced_drop(c, uc, wait, false, false)?;
        }
    }
    Ok(())
}

fn set_aim(c: &mut impl TickCalls, tc: Ptr, (ax, ay): (i32, i32)) -> R<()> {
    c.set_i32(tc, 0xa8, ax, "+0xa8 aim x")?;
    c.set_i32(tc, 0xac, ay, "+0xac aim y")
}
