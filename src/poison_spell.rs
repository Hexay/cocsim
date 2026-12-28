//! Poison spells: the area apply on each spell tick and the per-victim poison it leaves.
use super::area_hit::{layer_ok, targetable};
use super::grid::gather;
use super::hit::{HP, heal_blocked};
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, hitpoint_getter};
use super::projectile_land::ProjCalls;
use super::quake::sdiv;
use super::spell_tick::{lv, radius, scalar, strike_offset};
use super::squad_defer::Squads;
use super::target_class::target_class;
use super::target_tests::{disabled, is_hero};

/// A stronger poison rescales the strength to keep the same output, a weaker one adds a proportionally smaller step,
/// and an equal or first one adds a full step. Strength is capped at 1000, starts there without ramp, and lasts 640 ms.
pub fn poison_apply(c: &mut impl Mem, hp: Ptr, dps: i32, ramp: bool) -> R<()> {
    let s = c.i32(hp, 0x5c, "hp+0x5c poison")?;
    let band: i32 = if (s as u32) < 1000 { 0x88 } else { 0 };
    let band = if (s as u32) < 0x140 { 0x18 } else { band };
    let mut step = if s < 0x50 { 8 } else { band };
    let mut base = s;
    let old = c.i32(hp, 0x64, "hp+0x64 poison damage")?;
    if old == 0 {
        c.set_i32(hp, 0x64, dps, "hp+0x64 poison damage")?;
    } else if old < dps {
        c.set_i32(hp, 0x64, dps, "hp+0x64 poison damage")?;
        base = sdiv(old.wrapping_mul(s), dps);
    } else if old > dps {
        step = sdiv(step.wrapping_mul(dps), old);
    }
    let v = base.wrapping_add(step);
    let v = if !ramp || v >= 1000 { 1000 } else { v };
    c.set_i32(hp, 0x5c, v, "hp+0x5c poison")?;
    c.set_i32(hp, 0x60, 0x280, "hp+0x60 poison timer")
}

pub fn poison(c: &mut impl ProjCalls, s: Ptr) -> R<()> {
    let (ox, oy) = strike_offset(c, s)?;
    let x = c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox);
    let y = c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy);
    let r = radius(c, s)?;
    let dps = lv(c, s, 0x2d0, "SpellData+0x2d0 PoisonDPS")?;
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    let layer = 1 + (scalar(c, s, 0x2e1, "SpellData+0x2e1 PoisonAffectAir")? != 0) as i32;
    let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
    let hero_pct = scalar(c, s, 0x2ac, "SpellData+0x2ac HeroDamageMultiplier")?;
    let guard_pct = scalar(c, s, 0x2b0, "SpellData+0x2b0 GuardianDamageMultiplier")?;
    let ramp = scalar(c, s, 0x2e0, "SpellData+0x2e0 PoisonIncreaseSlowly")? != 0;
    let chars_only = (dps >= 1 && team == 1) || (dps < 0 && team == 0);
    let p = Poison { dps, team, layer, mask, hero_pct, guard_pct, ramp };
    let mut squads = Squads::default();
    for obj in gather(c, (x, y), r, chars_only, true)? {
        if !squads.defer(c, (x, y), dps, team, obj)? {
            victim(c, &p, obj, None)?;
        }
    }
    for obj in squads.take() {
        victim(c, &p, obj, Some(&mut squads))?;
    }
    Ok(())
}

struct Poison {
    dps: i32,
    team: i32,
    layer: i32,
    mask: u32,
    hero_pct: i32,
    guard_pct: i32,
    ramp: bool,
}

fn victim(c: &mut impl ProjCalls, p: &Poison, obj: Ptr, squads: Option<&mut Squads>) -> R<()> {
    let hp = hitpoint_getter(c, obj)?;
    if !targetable(c, obj)? || hp == 0 || disabled(c, obj)? || c.hp_i32(hp, HP, "hp+0x20 hp")? == 0 {
        return Ok(());
    }
    let cb = combat_getter(c, obj)?;
    if cb != 0 && c.u8(cb, 0x27c, "combat+0x27c")? != 0 {
        return Ok(());
    }
    let pass = if c.i32(hp, 0x14, "hp+0x14 team")? == p.team {
        p.dps == 0 || (p.dps < 0 && !heal_blocked(c, hp)?)
    } else {
        p.dps >= 0
    };
    if !pass || target_class(c, obj)? & p.mask != 0 || !layer_ok(c, obj, p.layer)? {
        return Ok(());
    }
    if let Some(squads) = squads && !squads.admit(c, obj)? {
        return Ok(());
    }
    let mut d = p.dps;
    if is_hero(c, obj)? {
        d = d.wrapping_mul(p.hero_pct) / 100;
    }
    if c.get_type(obj)? == 1 {
        let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
        if c.def_word(data, 0x234, "CharacterData+0x234")? != 0 {
            d = d.wrapping_mul(p.guard_pct) / 100;
        }
    }
    poison_apply(c, hp, d, p.ramp)
}
