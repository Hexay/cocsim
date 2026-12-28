//! The per-sub-step spell update: deploy, charge and pulse clocks, strike offsets, damage pulses and the pulse count.
use super::area_falloff::{Falloff, area_falloff};
use super::area_hit::{Area, area_hit};
use super::mem::{Ptr, R, missing};
use super::projectile_land::ProjCalls;
use super::quake::quake;
use super::spell_deploy::{chain, sync};
use super::spell_gates::effect_gates;
use super::spell_status::{freeze, invisibility, stun};
use super::spell_target::{first_update, revive};

const LEVEL: u64 = 0x130;

/// ms → 16.67 ms steps, C division (`ms·60/1000`).
fn steps(ms: i32) -> i32 {
    ms.wrapping_mul(60) / 1000
}

pub(super) fn lv(c: &mut impl ProjCalls, s: Ptr, off: u64, what: &str) -> R<i32> {
    let l = c.i32(s, LEVEL, "spell+0x130 level")?;
    c.spell_level_word(s, off, l, what)
}

pub(super) fn scalar(c: &mut impl ProjCalls, s: Ptr, off: u64, what: &str) -> R<i32> {
    c.spell_level_word(s, off, 0, what)
}

fn add(c: &mut impl ProjCalls, s: Ptr, off: u64, d: i32, what: &str) -> R<i32> {
    let v = c.i32(s, off, what)?.wrapping_add(d);
    c.set_i32(s, off, v, what)?;
    Ok(v)
}

fn flag(c: &mut impl ProjCalls, s: Ptr, off: u64, v: u8, what: &str) -> R<()> {
    c.write(s + off, 1, v as u64, what)
}

/// +0x134 when set, else Radius data +0x170.
pub(super) fn radius(c: &mut impl ProjCalls, s: Ptr) -> R<i32> {
    let r = c.i32(s, 0x134, "spell+0x134 radius")?;
    if r > 0 { Ok(r) } else { lv(c, s, 0x170, "SpellData+0x170 Radius") }
}

fn battle_over(c: &mut impl ProjCalls, s: Ptr) -> R<bool> {
    let level = c.ptr(s, 8, "spell+0x8 level")?;
    let gm = c.ptr(level, 0x58, "level+0x58 game mode")?;
    Ok(c.i32(gm, 0, "gm+0x0 state")? == 4 && c.i32(gm, 4, "gm+0x4 sub-state")? & !1 == 10)
}

/// Offset of strike `n` within `RandomRadius`, from the spell's seed.
fn strikes(c: &mut impl ProjCalls, s: Ptr, n: i32) -> R<()> {
    c.set_i32(s, 0x158, 0, "spell+0x158 strike y")?;
    c.set_i32(s, 0x154, 0, "spell+0x154 strike x")?;
    let r = lv(c, s, 0x180, "SpellData+0x180 RandomRadius")?;
    if r < 1 || n < 1 {
        return Ok(());
    }
    let seed = c.i32(s, 0x114, "spell+0x114 seed")? as u32;
    let (x, y) = crate::rng::strike_offset(seed, n as u32, r);
    c.set_i32(s, 0x154, x, "spell+0x154 strike x")?;
    c.set_i32(s, 0x158, y, "spell+0x158 strike y")
}

/// No offset when `RandomRadiusAffectsOnlyGfx` is set.
pub(crate) fn strike_offset(c: &mut impl ProjCalls, s: Ptr) -> R<(i32, i32)> {
    if scalar(c, s, 0x27c, "SpellData+0x27c RandomRadiusAffectsOnlyGfx")? != 0 {
        return Ok((0, 0));
    }
    Ok((c.i32(s, 0x154, "spell+0x154 strike x")?, c.i32(s, 0x158, "spell+0x158 strike y")?))
}

pub fn spell_tick(c: &mut impl ProjCalls, s: Ptr) -> R<()> {
    if c.u8(s, 0x162, "spell+0x162")? != 0 {
        flag(c, s, 0x162, 0, "spell+0x162")?;
        add(c, s, 0x1b8, 1, "spell+0x1b8")?;
    }
    if c.u8(s, 0x15c, "spell+0x15c first update done")? == 0 {
        if scalar(c, s, 0x488, "SpellData+0x488 TargetingRadius")? >= 1 {
            first_update(c, s)?;
        }
        flag(c, s, 0x15c, 1, "spell+0x15c first update done")?;
    }
    chain(c, s)?;
    let deploy = add(c, s, 0x13c, 1, "spell+0x13c deploy clock")?;
    if deploy < steps(scalar(c, s, 0x270, "SpellData+0x270 DeployTimeMS")?) {
        return Ok(());
    }
    let over = battle_over(c, s)?;
    if c.u8(s, 0x15d, "spell+0x15d deployed")? == 0 {
        let target = c.ptr(s, 0x1d8, "spell+0x1d8 target")?;
        if target != 0 {
            sync(c, s, target)?;
        }
        if target != 0 || scalar(c, s, 0x488, "SpellData+0x488 TargetingRadius")? < 1 {
            let d = scalar(c, s, 0x268, "SpellData+0x268 DeployEffect2Delay")?;
            c.set_i32(s, 0x14c, if d > 0 { d } else { 0 }, "spell+0x14c deploy effect 2 delay")?;
        }
        flag(c, s, 0x15d, 1, "spell+0x15d deployed")?;
    }
    let team = c.i32(s, 0x150, "spell+0x150 team")?;
    if lv(c, s, 0x1f0, "SpellData+0x1f0 ChargingEffect")? != 0 {
        charge(c, s)?;
    }
    if team == 1 {
        let level = c.ptr(s, 8, "spell+0x8 level")?;
        let gm = c.ptr(level, 0x58, "level+0x58 game mode")?;
        if c.i32(gm, 0x64, "gm+0x64")? >= 0 {
            if c.u8(s, 0x15e, "spell+0x15e ended")? == 0 {
                flag(c, s, 0x15e, 1, "spell+0x15e ended")?;
                let hits = lv(c, s, 0x178, "SpellData+0x178 NumberOfHits")?;
                c.set_i32(s, 0x148, hits, "spell+0x148 pulses")?;
            }
            return Ok(());
        }
    }
    let clock = add(c, s, 0x138, 1, "spell+0x138 pulse clock")?;
    let n = c.i32(s, 0x148, "spell+0x148 pulses")?;
    let every = steps(lv(c, s, 0x188, "SpellData+0x188 TimeBetweenHitsMS")?);
    if clock < steps(scalar(c, s, 0x26c, "SpellData+0x26c HitTimeMS")?).wrapping_add(every.wrapping_mul(n)) {
        return Ok(());
    }
    let hits = lv(c, s, 0x178, "SpellData+0x178 NumberOfHits")?;
    if n >= hits && hits > 0 {
        return Ok(());
    }
    strikes(c, s, n)?;
    let (ox, oy) = strike_offset(c, s)?;
    let mut recalled = 0;
    if !over {
        pulse(c, s, team, ox, oy)?;
        recalled = effect_gates(c, s, team, ox, oy)?;
    }
    tail(c, s, team, clock, every, ox, oy, recalled)
}

fn charge(c: &mut impl ProjCalls, s: Ptr) -> R<()> {
    let k = add(c, s, 0x140, 1, "spell+0x140 charge clock")?;
    let m = c.i32(s, 0x144, "spell+0x144 strikes")?;
    let every = steps(lv(c, s, 0x188, "SpellData+0x188 TimeBetweenHitsMS")?);
    if k < steps(scalar(c, s, 0x274, "SpellData+0x274 ChargingTimeMS")?).wrapping_add(every.wrapping_mul(m)) {
        return Ok(());
    }
    let hits = lv(c, s, 0x178, "SpellData+0x178 NumberOfHits")?;
    if m >= hits && hits > 0 {
        return Ok(());
    }
    strikes(c, s, m)?;
    c.set_i32(s, 0x144, m + 1, "spell+0x144 strikes")?;
    if hits <= 0 && m >= 0x400 {
        c.set_i32(s, 0x144, 0, "spell+0x144 strikes")?;
        c.set_i32(s, 0x140, k.wrapping_sub(every.wrapping_mul(m + 1)), "spell+0x140 charge clock")?;
    }
    Ok(())
}

fn pulse(c: &mut impl ProjCalls, s: Ptr, team: i32, ox: i32, oy: i32) -> R<()> {
    let mut dmg = lv(c, s, 0x108, "SpellData+0x108 Damage")?;
    if dmg != 0 && scalar(c, s, 0x350, "SpellData+0x350 ScaleByTH")? != 0 {
        return missing("unsupported ScaleByTH damage");
    }
    let boost = c.i32(s, 0x1bc, "spell+0x1bc damage boost")?;
    if boost != 0 {
        dmg = (boost.wrapping_mul(dmg) / 100).wrapping_add(dmg);
    }
    let permil = lv(c, s, 0x120, "SpellData+0x120 BuildingDamagePermil")? != 0
        || lv(c, s, 0x118, "SpellData+0x118 TroopDamagePermil")? != 0;
    let r = radius(c, s)?;
    if permil && r >= 1 {
        // The layer must be set before the quake and area hit below read it.
        c.set_i32(s, 0x1ac, 1, "spell+0x1ac layer")?;
        let (x, y) = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
        quake(c, s, x, y, team)?;
    }
    let level = c.ptr(s, 8, "spell+0x8 level")?;
    let gm = c.ptr(level, 0x58, "level+0x58 game mode")?;
    if c.ptr(gm, 0x88, "gm+0x88 damage modifier")? != 0 {
        return missing("unsupported spell damage modifier");
    }
    if dmg == 0 || r < 1 {
        return Ok(());
    }
    let mut min = lv(c, s, 0x110, "SpellData+0x110 MinDamage")?;
    if boost != 0 {
        min = (boost.wrapping_mul(min) / 100).wrapping_add(min);
    }
    let debris = ["DebrisProjectileCenter", "DebrisProjectileFindNewTarget", "DebrisProjectileCenterNearestBuilding"];
    for (off, name) in [0x230, 0x220, 0x228].into_iter().zip(debris) {
        if scalar(c, s, off, name)? != 0 {
            return missing("unsupported spell projectile launches");
        }
    }
    let min_r = scalar(c, s, 0x3e4, "SpellData+0x3e4 MinRadius")?;
    let falloff = min != 0 && min != dmg && min_r < r;
    let prefer = scalar(c, s, 0x2a0, "SpellData+0x2a0 PreferredTarget")?;
    let cone = scalar(c, s, 0x3e0, "SpellData+0x3e0 ConeAngle")?;
    let a = Area {
        src_gid: 0, x: c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), y: c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy),
        radius: r, damage: dmg, class: prefer as Ptr,
        class_pct: scalar(c, s, 0x2a8, "SpellData+0x2a8 PreferredTargetDamageMod")?.wrapping_mul(100),
        team, layer: c.i32(s, 0x1ac, "spell+0x1ac layer")?, mask: scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32,
        push: 0, push_time: 0, push_limit: 0, hero_pct: scalar(c, s, 0x2ac, "SpellData+0x2ac HeroDamageMultiplier")?, src: s,
        wall_pct: scalar(c, s, 0x3d4, "SpellData+0x3d4 DamageTHPercent")?,
        slow: scalar(c, s, 0x3d0, "SpellData+0x3d0 PauseCombatComponentsMs")?,
        cone, aim: if cone > 1 { c.i32(s, 0x1a8, "spell+0x1a8 cone aim")? } else { 0 }, reflect: true,
        hide_vfx: scalar(c, s, 0x410, "SpellData+0x410 HideImmunityVFX")? != 0,
    };
    if !falloff {
        return area_hit(c, &a);
    }
    // `MinRadius` applies here only with `FalloffDamageNotAppliedInsideMinRadius`.
    let inside = scalar(c, s, 0x3e8, "SpellData+0x3e8 FalloffDamageNotAppliedInsideMinRadius")? != 0;
    let a = Area { wall_pct: 100, slow: 0, ..a };
    area_falloff(c, &Falloff { a, min_damage: min, inner: min_r, min_radius: if inside { min_r } else { 0 } })
}

#[allow(clippy::too_many_arguments)]
fn tail(c: &mut impl ProjCalls, s: Ptr, team: i32, clock: i32, every: i32, ox: i32, oy: i32, recalled: i32) -> R<()> {
    if c.u8(s, 0x163, "spell+0x163 pulsed")? == 0 && team == 0 && lv(c, s, 0x190, "SpellData+0x190 JumpBoostMS")? != 0 {
        super::spell_jump::first_pulse(c, s)?;
    }
    freeze(c, s, ox, oy)?;
    invisibility(c, s, ox, oy)?;
    revive(c, s)?;
    if lv(c, s, 0x1c0, "unsupported change team")? != 0 {
        return missing("unsupported change team");
    }
    stun(c, s, ox, oy)?;
    let given = scalar(c, s, 0x3f8, "SpellData+0x3f8 GiveSpecialAbility (GlobalID)")? as u32;
    if given != 0 {
        let r = radius(c, s)?;
        let at = (c.i32(s, 0x20, "spell+0x20 x")?.wrapping_add(ox), c.i32(s, 0x24, "spell+0x24 y")?.wrapping_add(oy));
        let lvl = lv(c, s, 0x400, "SpellData+0x400 GivenSpecialAbilityLevel")?;
        let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
        super::give_ability::give_special_ability(c, s, at, r, given, lvl, team, mask)?;
    }
    flag(c, s, 0x163, 1, "spell+0x163 pulsed")?;
    let n = c.i32(s, 0x148, "spell+0x148 pulses")?;
    c.set_i32(s, 0x148, n + 1, "spell+0x148 pulses")?;
    let hits = lv(c, s, 0x178, "SpellData+0x178 NumberOfHits")?;
    if hits > 0 {
        if n + 1 < hits {
            return Ok(());
        }
        // Tombstones are placed from their own random stream, can be walked through and are never targeted.
        flag(c, s, 0x15e, 1, "spell+0x15e ended")?;
        if c.ptr(s, 0x178, "spell+0x178 recall list")? != 0 && super::spell_recall::hand_over(c, s, recalled)? {
            return Ok(());
        }
    } else if n >= 0x400 {
        c.set_i32(s, 0x148, 0, "spell+0x148 pulses")?;
        c.set_i32(s, 0x138, clock.wrapping_sub(every.wrapping_mul(n + 1)), "spell+0x138 pulse clock")?;
    }
    Ok(())
}

