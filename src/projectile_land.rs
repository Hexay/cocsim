//! Projectile arrival and impact: the damage countdown, hits on a single target, splash and hit spells.
use super::shot::ShotCalls;
use super::area_falloff::{Falloff, area_falloff};
use super::area_hit::{Area, AreaCalls, area_hit};
use super::reflect::reflects_damage;
use super::boost_aura::apply_boost;
use super::bucket::prefer_helper;
use super::hit::{heal_blocked, hit};
use super::hit_poison::ability_on_hit;
use super::hit_spell::{HitSpellCalls, cast};
use super::mem::{Mem, Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup};
use super::pierce_victim::{PUSH, push, set_pair};
use super::projectile_turn::{fly_through, turn_back};
use super::spell_status::{apply_slow, apply_stun};
use super::step::is_siege;
use super::tick_calls::TickCalls;
use super::vt::{data_type, x, y};

pub const TARGET: u64 = 0x168;
pub const DELAY: u64 = 0x244;
pub(super) const SPLASH: u64 = 0x1c4;
pub(super) const PIERCE: u64 = 0x281;
pub(super) const WAVE: u64 = 0x20c;

pub trait ProjCalls: TickCalls + AreaCalls + HitSpellCalls + ShotCalls {}
impl<T: TickCalls + AreaCalls + HitSpellCalls + ShotCalls> ProjCalls for T {}

/// The damage percent at the share of `MaxTravelTime` flown, interpolated between the table's steps.
fn flight_percent(c: &mut impl ProjCalls, p: Ptr, def: Ptr) -> R<i32> {
    let n = c.level_word(def, 0xfc, 0, "ProjectileData+0xfc time percent count")? as i32;
    if n < 2 || n != c.level_word(def, 0x10c, 0, "ProjectileData+0x10c scale percent count")? as i32 {
        return Ok(100);
    }
    let max = c.i32(def, 0xb4, "ProjectileData+0xb4 MaxTravelTime")?;
    let at = (c.i32(p, 0x240, "proj+0x240 age")?.wrapping_mul(100) / max).clamp(0, 100);
    let mut step = None;
    for i in 0..n - 1 {
        let end = c.level_word(def, 0xf0, i + 1, "ProjectileData+0xf0 time percent")? as i32;
        if end >= at && step.is_none_or(|(_, e)| end < e) {
            step = Some((i, end));
        }
    }
    let Some((i, end)) = step else { return Ok(100) };
    let start = c.level_word(def, 0xf0, i, "ProjectileData+0xf0 time percent")? as i32;
    let a = c.level_word(def, 0x100, i, "ProjectileData+0x100 scale percent")? as i32;
    let b = c.level_word(def, 0x100, i + 1, "ProjectileData+0x100 scale percent")? as i32;
    Ok(((b - a).wrapping_mul(at - start) / (end - start).max(1) + a).clamp(0, 100))
}

/// Returns -1 without smooth damage, 0 without a hit spell, else that spell's damage raised by `boost` percent.
fn smooth_floor(c: &mut impl ProjCalls, def: Ptr, boost: i32) -> R<i32> {
    if c.u8(def, 0x97, "ProjectileData+0x97 SmoothDamage")? == 0 {
        return Ok(-1);
    }
    let gid = c.i32(def, 0xa0, "ProjectileData+0xa0 HitSpell")? as u32;
    if gid == 0 {
        return Ok(0);
    }
    let spell = c.spell_data(gid);
    let lvl = c.i32(def, 0xa8, "ProjectileData+0xa8 HitSpellLevel")?;
    let d = c.level_word(spell, 0x108, lvl, "SpellData+0x108 Damage")? as i32;
    Ok(if boost != 0 { d.wrapping_mul(boost) / 100 + d } else { d })
}

/// None when the class's damage percent is 100, since the class then changes nothing.
fn class_of(c: &mut impl ProjCalls, p: Ptr) -> R<Ptr> {
    if c.i32(p, 0x1e0, "proj+0x1e0 class percent")? == 100 { Ok(0) } else { c.ptr(p, 0x1d8, "proj+0x1d8 class") }
}

/// Splash damage, which falls off with distance when the smooth damage floor is below the full damage.
fn splash(c: &mut impl ProjCalls, p: Ptr, x: i32, y: i32, dmg: i32, mask: u32) -> R<()> {
    let def = c.ptr(p, 0x18, "proj+0x18 data")?;
    let boost = c.i32(p, 0x29c, "proj+0x29c boost")?;
    let floor = smooth_floor(c, def, boost)?;
    let a = Area {
        src_gid: c.i32(p, 0x160, "proj+0x160 source gid")?, x, y,
        radius: c.i32(p, SPLASH, "proj+0x1c4 splash")?, damage: dmg,
        class: class_of(c, p)?, class_pct: c.i32(p, 0x1e0, "proj+0x1e0 class percent")?,
        team: c.i32(p, 0x1c8, "proj+0x1c8 team")?, layer: c.i32(p, 0x1e8, "proj+0x1e8 layer")?, mask,
        push: c.i32(p, 0x1ec, "proj+0x1ec push")?, push_time: c.i32(p, 0x1f0, "proj+0x1f0 push time")?,
        push_limit: c.i32(p, 0x1f4, "proj+0x1f4 push housing limit")?, hero_pct: c.i32(p, 0x288, "proj+0x288 hero multiplier")?,
        src: c.ptr(p, 0x158, "proj+0x158 source")?, wall_pct: 100, slow: 0, cone: 0, aim: 0,
        reflect: c.u8(p, 0x284, "proj+0x284 reflects")? != 0, hide_vfx: false,
    };
    if floor < 0 || dmg <= floor {
        return area_hit(c, &a);
    }
    area_falloff(c, &Falloff { a, min_damage: floor, inner: 0, min_radius: 0 })
}

pub fn arrive(c: &mut impl ProjCalls, p: Ptr, pct: i32, early: bool) -> R<()> {
    let def = c.ptr(p, 0x18, "proj+0x18 data")?;
    let pierce = c.u8(p, PIERCE, "proj+0x281 pierce")? != 0;
    if pierce && c.u8(def, 0xd8, "ProjectileData+0xd8 ReturningProjectile")? != 0 && turn_back(c, p)? {
        return Ok(());
    }
    let delay = c.i32(def, 0xb8, "ProjectileData+0xb8 DamageDelay")?;
    c.set_i32(p, DELAY, delay, "proj+0x244 damage delay")?;
    impact(c, p, pct)?;
    let through = pierce && c.u8(def, 0x92, "ProjectileData+0x92 tracks")? != 0 && c.ptr(p, TARGET, "proj+0x168 target")? != 0;
    if through {
        fly_through(c, p)?;
    } else {
        c.write(p + 0x1e4, 1, 1, "proj+0x1e4 arrived")?;
    }
    if c.u8(p, 0x283, "proj+0x283")? != 0 {
        return Ok(());
    }
    let t = c.ptr(p, TARGET, "proj+0x168 target")?;
    if t != 0 {
        let slow = c.i32(p, 0x1f8, "proj+0x1f8 slow ticks")?;
        if slow > 0 {
            let pct = c.i32(p, 0x1fc, "proj+0x1fc slow")?;
            apply_slow(c, t, slow, 0, pct)?;
        }
        let stun = c.i32(p, 0x208, "proj+0x208 freeze")?;
        if stun > 0 {
            apply_stun(c, t, stun)?;
        }
        if c.i32(p, 0x254, "proj+0x254 bounces")? > 0 && !early && !through && c.leave_tail(p) {
            return Ok(());
        }
    }
    arrive_tail(c, p, early, through)
}

pub fn arrive_tail(c: &mut impl ProjCalls, p: Ptr, early: bool, through: bool) -> R<()> {
    let def = c.ptr(p, 0x18, "proj+0x18 data")?;
    let t = c.ptr(p, TARGET, "proj+0x168 target")?;
    if t != 0 && c.i32(p, 0x254, "proj+0x254 bounces")? > 0 && !early {
        super::ricochet::contact_bounce(c, p, t)?;
    }
    if c.ptr(p, 0x1a0, "proj+0x1a0 HitSpell")? != 0 {
        cast(c, p, early)?;
    }
    let src = c.ptr(p, 0x158, "proj+0x158 source")?;
    if src != 0 {
        let sc = combat_getter(c, src)?;
        if sc != 0 && c.u8(sc, 0x296, "combat+0x296")? != 0 {
            // A projectile has no footprint.
            let (px, py) = (c.i32(p, 0x20, "proj+0x20 x")?, c.i32(p, 0x24, "proj+0x24 y")?);
            c.spawn_on_landing(src, px, py)?;
        }
    }
    if c.u8(def, 0x92, "ProjectileData+0x92 tracks")? != 0 && t != 0 && c.ptr(t, 0x58, "obj+0x58 movement")? != 0 {
        if c.u8(def, 0xe7, "ProjectileData+0xe7")? != 0 {
            return missing("unsupported pull on arrival");
        }
        if c.i32(p, 0x1ec, "proj+0x1ec push")? > 0 {
            // +0x178 = aim (+0x170, 1/8) − launch (+0x224)
            let (ax, ay) = (c.i32(p, 0x170, "proj+0x170 aim x")? >> 3, c.i32(p, 0x174, "proj+0x174 aim y")? >> 3);
            let (lx, ly) = (c.i32(p, 0x224, "proj+0x224 launch x")?, c.i32(p, 0x228, "proj+0x228 launch y")?);
            set_pair(c, p, PUSH, (ax.wrapping_sub(lx), ay.wrapping_sub(ly)), "proj+0x178 push vector")?;
            push(c, p, t, true)?;
        }
    }
    c.write(p + 0x28d, 1, 0, "proj+0x28d")?;
    if src != 0 && c.get_type(src)? == 0 {
        c.write(src + 0x174, 1, 0, "building+0x174")?;
        let carried = c.u8(p, 0x28c, "proj+0x28c")?;
        c.write(src + 0x176, 1, (carried ^ 1) as u64, "building+0x176")?;
    }
    if c.u8(p, 0x280, "proj+0x280 queued")? != 0 && !early {
        super::bounce_queue::pop(c, p)?;
    }
    if through {
        c.write(p + TARGET, 8, 0, "proj+0x168 target (flown through)")?;
    }
    Ok(())
}

/// Runs the damage countdown, then hits the target or splashes.
pub fn impact(c: &mut impl ProjCalls, p: Ptr, pct: i32) -> R<()> {
    let d = c.i32(p, DELAY, "proj+0x244 damage delay")?;
    c.set_i32(p, DELAY, d.wrapping_sub(0x10), "proj+0x244 damage delay")?;
    if d - 0x10 != 0 && d > 0xf {
        return Ok(());
    }
    c.set_i32(p, DELAY, i32::MIN, "proj+0x244 damage done")?;
    let scaled = c.i32(p, 0x198, "proj+0x198 damage")?.wrapping_mul(pct);
    let dmg = scaled / 100;
    let mut t = c.ptr(p, TARGET, "proj+0x168 target")?;
    let def = c.ptr(p, 0x18, "proj+0x18 data")?;
    if c.u8(def, 0x92, "ProjectileData+0x92 tracks")? != 0 && c.u8(p, PIERCE, "proj+0x281 pierce")? != 0 && t != 0 {
        return missing("unsupported penetrating hit-once list");
    }
    if t != 0 {
        if hitpoint_getter(c, t)? != 0 {
            unit_impact(c, p, t, dmg)?;
        }
        // A lethal hit can make the target dash and be dropped, and the ground splash then lands as well.
        t = c.ptr(p, TARGET, "proj+0x168 target")?;
    }
    if t == 0 && c.u8(p, PIERCE, "proj+0x281 pierce")? == 0 && c.i32(p, SPLASH, "proj+0x1c4 splash")? > 0 && c.i32(p, WAVE, "proj+0x20c wave")? == 0 {
        let (x, y) = (c.i32(p, 0x170, "proj+0x170 x")? >> 3, c.i32(p, 0x174, "proj+0x174 y")? >> 3);
        return splash(c, p, x, y, dmg, if scaled > -100 { 0 } else { 0x3c });
    }
    Ok(())
}

/// The first of the hero, pet and siege machine multipliers that applies and is not 100 scales the trap's damage.
pub(crate) fn trap_damage(c: &mut impl Mem, trap: Ptr, t: Ptr, dmg: i32) -> R<i32> {
    if t == 0 {
        return Ok(dmg);
    }
    let data = c.ptr(trap, 0x18, "trap+0x18 data")?;
    // only a character's data can be HeroData / PetData (see unit_impact)
    let kind = if c.get_type(t)? == 1 { let d = c.ptr(t, 0x18, "obj+0x18 data")?; data_type(c, d)? } else { 0 };
    for (off, applies) in [(0x2d0, 0x1b), (0x2d4, 0x48)] {
        if kind == applies {
            let m = c.i32(data, off, "TrapData damage multiplier")?;
            if m != 100 {
                return Ok(m.wrapping_mul(dmg) / 100);
            }
        }
    }
    if is_siege(c, t)? {
        let m = c.i32(data, 0x2d8, "TrapData+0x2d8 siege multiplier")?;
        if m != 100 {
            return Ok(m.wrapping_mul(dmg) / 100);
        }
    }
    Ok(dmg)
}

pub(crate) fn unit_impact(c: &mut impl ProjCalls, p: Ptr, t: Ptr, dmg: i32) -> R<()> {
    if c.u8(p, 0x283, "proj+0x283")? != 0 {
        return Ok(());
    }
    let hp = hitpoint_getter(c, t)?;
    if hp == 0 {
        return Ok(());
    }
    let raw = dmg;
    let class = class_of(c, p)?;
    let mut dmg = dmg;
    if prefer_helper(c, class, t)? {
        dmg = c.i32(p, 0x1e0, "proj+0x1e0 class percent")?.wrapping_mul(dmg) / 100;
    }
    // Only a character's data can be hero data.
    let tdata = if c.get_type(t)? == 1 { c.ptr(t, 0x18, "obj+0x18 data")? } else { 0 };
    if tdata != 0 && data_type(c, tdata)? == 0x1b {
        dmg = c.i32(p, 0x288, "proj+0x288 hero multiplier")?.wrapping_mul(dmg) / 100;
    }
    let def = c.ptr(p, 0x18, "proj+0x18 data")?;
    if c.i32(def, 0xb4, "ProjectileData+0xb4 MaxTravelTime")? != 0 && c.u8(def, 0xe8, "ProjectileData+0xe8 ScaleDamageByDistance")? != 0 {
        dmg = flight_percent(c, p, def)?.wrapping_mul(dmg) / 100;
    }
    let src = c.ptr(p, 0x158, "proj+0x158 source")?;
    if src != 0 && c.get_type(src)? == 4 {
        dmg = trap_damage(c, src, t, dmg)?;
    }
    if dmg < 0 && heal_blocked(c, hp)? {
    } else if c.i32(p, SPLASH, "proj+0x1c4 splash")? >= 1 {
        let (tx, ty) = (x(c, t)?, y(c, t)?);
        splash(c, p, tx, ty, raw, (raw >> 31 & 0x3c) as u32)?;
    } else {
        let src_gid = c.i32(p, 0x160, "proj+0x160 source gid")?;
        hit(c, hp, dmg, src_gid, src)?;
        let tc = combat_getter(c, t)?;
        if tc != 0 && c.u8(p, 0x284, "proj+0x284 reflects")? != 0 {
            reflects_damage(c, tc, src, dmg)?;
        }
        let slow = c.i32(p, 0x1f8, "proj+0x1f8 slow ticks")?;
        if c.u8(p, PIERCE, "proj+0x281 pierce")? != 0 && slow > 0 {
            let pct = c.i32(p, 0x1fc, "proj+0x1fc slow strength")?;
            apply_slow(c, t, slow, 0, pct)?;
        }
        let mods = if src != 0 { modifier_lookup(c, src)? } else { 0 };
        if mods != 0 {
            ability_on_hit(c, mods, t)?;
        }
    }
    // A defense hit by this shot is slowed for 120 logic ticks.
    let pct = c.i32(def, 0x9c, "ProjectileData+0x9c SlowdownDefencePercent")?;
    if pct >= 1 && c.get_type(t)? == 0 {
        let tc = combat_getter(c, t)?;
        if tc != 0 {
            apply_boost(c, tc, 100, pct.wrapping_neg(), 0x78, -1)?;
        }
    }
    Ok(())
}
