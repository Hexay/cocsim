//! The projectile's 16 ms step: flight, retargeting, arrival, piercing and the Air Sweeper wave.
use super::air_sweeper::air_sweeper_wave;
use super::gather_key::{len2, octile};
use super::fire_aim::set_length;
use super::area_hit::targetable;
use super::extra_health::chars_within;
use super::hit::HP;
use super::mem::{Ptr, R, missing};
use super::mover::length;
use super::pierce::{layer_ok, pierce_scan};
use super::object::{combat_getter, hitpoint_getter, hp_0_test, movement_getter};
use super::target_tests::cloaked;
use super::barrier::arrival_test;
use super::projectile_land::{DELAY, ProjCalls, TARGET, arrive, impact};
use super::range::in_range;
use super::vt;
use super::zone::zone_modifier;

const AIM: u64 = 0x170;
const POS: u64 = 0x24c;
const AGE: u64 = 0x240;
const VEC: u64 = 0x178;

fn pair(c: &mut impl ProjCalls, p: Ptr, off: u64, what: &str) -> R<(i32, i32)> {
    Ok((c.i32(p, off, what)?, c.i32(p, off + 4, what)?))
}

fn set_pair(c: &mut impl ProjCalls, p: Ptr, off: u64, v: (i32, i32), what: &str) -> R<()> {
    c.set_i32(p, off, v.0, what)?;
    c.set_i32(p, off + 4, v.1, what)
}

fn sync_position(c: &mut impl ProjCalls, p: Ptr, x: i32, y: i32) -> R<()> {
    set_pair(c, p, 0x20, (x, y), "obj+0x20 position")
}

/// Returns the percent of the zone the projectile is in, and records its strength.
fn zone_at(c: &mut impl ProjCalls, p: Ptr) -> R<Option<i32>> {
    let at = pair(c, p, 0x20, "obj+0x20 position")?;
    let (strength, pct) = zone_modifier(c, at.0, at.1, p + VEC, "proj+0x178 zone modifier")?;
    if strength == i32::MAX {
        return Ok(None);
    }
    c.set_i32(p, 0x230, strength, "proj+0x230 zone speed")?;
    Ok(Some(pct))
}

fn drop_target(c: &mut impl ProjCalls, p: Ptr, def: Ptr) -> R<()> {
    let radius = c.i32(def, 0xdc, "ProjectileData+0xdc RetargetRadius")?;
    let t = c.ptr(p, TARGET, "proj+0x168 target")?;
    if t != 0 && c.get_type(t)? == 1 {
        let burrowed = c.u8(t, 0x194, "character+0x194")? != 0 && c.u8(t, 0x195, "character+0x195")? == 0;
        if burrowed || (radius > 0 && !hp_0_test(c, t)?) {
            c.write(p + TARGET, 8, 0, "proj+0x168 target")?;
            c.set_i32(p, 0x2a4, 0, "proj+0x2a4 retarget timer")?;
        }
    }
    let max = c.i32(def, 0xb4, "ProjectileData+0xb4 MaxTravelTime")?;
    let none = if max >= 1 && c.i32(p, AGE, "proj+0x240 age")? > max {
        c.write(p + TARGET, 8, 0, "proj+0x168 target")?;
        c.set_i32(p, 0x2a4, 0, "proj+0x2a4 retarget timer")?;
        let at = pair(c, p, 0x20, "obj+0x20 position")?;
        set_pair(c, p, AIM, (at.0 << 3, at.1 << 3), "proj+0x170 aim")?;
        true
    } else {
        c.ptr(p, TARGET, "proj+0x168 target")? == 0
    };
    if radius > 0 && none {
        let timer = c.i32(p, 0x2a4, "proj+0x2a4 retarget timer")?;
        if timer == 0 {
            let aim = pair(c, p, AIM, "proj+0x170 aim")?;
            let t = retarget_near_aim(c, p, (aim.0 >> 3, aim.1 >> 3), radius)?;
            c.write(p + TARGET, 8, t, "proj+0x168 target (retarget)")?;
            let every = c.i32(def, 0xe0, "ProjectileData+0xe0 RetargetTimer")?;
            return c.set_i32(p, 0x2a4, every, "proj+0x2a4 retarget timer");
        }
        c.set_i32(p, 0x2a4, timer - timer.min(0x10), "proj+0x2a4 retarget timer")?;
    }
    Ok(())
}

/// The targetable enemy character on the projectile's layer near the aim with the lowest gid.
fn retarget_near_aim(c: &mut impl ProjCalls, p: Ptr, at: (i32, i32), r: i32) -> R<Ptr> {
    let team = c.i32(p, 0x1c8, "proj+0x1c8 team")?;
    let mut best: Option<(i32, Ptr)> = None;
    for o in chars_within(c, at, r, 0)? {
        let hp = hitpoint_getter(c, o)?;
        if hp == 0 || c.hp_i32(hp, HP, "hp+0x20 hp")? == 0 || c.i32(hp, 0x14, "hp+0x14 team")? == team
            || !targetable(c, o)? || cloaked(c, o)? {
            continue;
        }
        let oc = combat_getter(c, o)?;
        if oc == 0 || c.i32(oc, 0x278, "combat+0x278")? >= 1 || c.ptr(oc, 0x4a0, "combat+0x4a0")? != 0
            || !layer_ok(c, p, o)? {
            continue;
        }
        let gid = c.i32(o, 0x30, "obj+0x30 gid")?;
        if best.is_none_or(|(g, _)| gid < g) {
            best = Some((gid, o));
        }
    }
    Ok(best.map_or(0, |(_, o)| o))
}

/// Aim at a tracked target that moves: its point ×8 plus the hit offset +0x190 / +0x194.
fn track_aim(c: &mut impl ProjCalls, p: Ptr) -> R<()> {
    let t = c.ptr(p, TARGET, "proj+0x168 target")?;
    if t == 0 || movement_getter(c, t)? == 0 {
        return Ok(());
    }
    let (x, y) = (vt::x(c, t)?, vt::y(c, t)?);
    let off = pair(c, p, 0x190, "proj+0x190 hit offset")?;
    set_pair(c, p, AIM, ((x << 3).wrapping_add(off.0), (y << 3).wrapping_add(off.1)), "proj+0x170 aim (track)")
}

/// The flight of a projectile that has not arrived; `zone` = a zone modifier holds it, `pct` its damage percent.
fn fly(c: &mut impl ProjCalls, p: Ptr, zone: bool, pct: i32) -> R<()> {
    let def = c.ptr(p, 0x18, "proj+0x18 data")?;
    let (t, src) = (c.ptr(p, TARGET, "proj+0x168 target")?, c.ptr(p, 0x158, "proj+0x158 source")?);
    if c.u8(p, 0x282, "proj+0x282 range drop")? != 0 && t != 0 && src != 0 {
        let combat = combat_getter(c, src)?;
        if combat != 0 && !in_range(c, combat, t, 100)? {
            c.write(p + TARGET, 8, 0, "proj+0x168 target (out of range)")?;
        }
    }
    drop_target(c, p, def)?;
    if c.u8(p, 0x281, "proj+0x281 pierce")? != 0 {
        pierce_scan(c, p, pct)?;
    }
    let mut term = c.i32(p, 0x22c, "proj+0x22c speed term")?;
    if zone {
        term = term.min(0xb8) + 0x10;
        c.set_i32(p, 0x22c, term, "proj+0x22c speed term")?;
    } else if term > 0 {
        term = term.max(4) - 4;
        c.set_i32(p, 0x22c, term, "proj+0x22c speed term")?;
    }
    if term != 0 {
        return missing("unsupported zone steering");
    }
    track_aim(c, p)?;
    let fixed = c.i32(def, 0xb0, "ProjectileData+0xb0 FixedTravelTime")?;
    let age = c.i32(p, AGE, "proj+0x240 age")?;
    let pos = pair(c, p, POS, "proj+0x24c position")?;
    let aim = pair(c, p, AIM, "proj+0x170 aim")?;
    let (mut dist, mut div) = (c.i32(def, 0x88, "ProjectileData+0x88 speed")?, 1000);
    if fixed != 0 {
        let left = fixed - age;
        let v = ((aim.0 - pos.0) >> 3, (aim.1 - pos.1) >> 3);
        set_pair(c, p, VEC, v, "proj+0x178 vector")?;
        if left != 0 && age <= fixed {
            (dist, div) = (length(v), left);
        }
    }
    let step = if div != 0 { (dist << 4) / div } else { 0 };
    let vec = (aim.0.wrapping_sub(pos.0), aim.1.wrapping_sub(pos.1));
    set_pair(c, p, VEC, vec, "proj+0x178 vector")?;
    let t1 = c.i32(p, 0x230, "proj+0x230 zone speed")?;
    let v = (step - t1).wrapping_mul(200 - term).wrapping_mul(8) / 200 + t1 * 8;
    if arrival_test(c, p, v)? {
        return arrive(c, p, pct, true);
    }
    if !(v.wrapping_mul(v) < len2(vec.0, vec.1) || age < fixed) {
        return arrive(c, p, pct, false);
    }
    set_pair(c, p, 0x180, vec, "proj+0x180 launch vector")?;
    let mut vec = vec;
    if c.u8(def, 0x94, "ProjectileData+0x94 UseNormalizeLenghtFix")? != 0 {
        let mut l = octile(vec.0, vec.1);
        if l > 0xfffe {
            loop {
                vec = (vec.0 >> 1, vec.1 >> 1);
                let old = l as u32;
                l = (old >> 1 & 0x7fff_ffff) as i32;
                if old <= 0x1fffd {
                    break;
                }
            }
        }
    }
    let vec = set_length(vec, v);
    set_pair(c, p, VEC, vec, "proj+0x178 vector")?;
    let delay = c.i32(p, 0x234, "proj+0x234 start delay")?;
    let at = if delay == 0 {
        let at = (pos.0.wrapping_add(vec.0), pos.1.wrapping_add(vec.1));
        set_pair(c, p, POS, at, "proj+0x24c position")?;
        at
    } else {
        c.set_i32(p, 0x234, delay.max(0x10) - 0x10, "proj+0x234 start delay")?;
        pos
    };
    sync_position(c, p, at.0 >> 3, at.1 >> 3)?;
    set_pair(c, p, 0x188, (vec.0 >> 3, vec.1 >> 3), "proj+0x188 step")
}

pub fn projectile_step(c: &mut impl ProjCalls, p: Ptr) -> R<()> {
    if c.u8(p, 0x248, "proj+0x248 started")? == 0 {
        c.write(p + 0x248, 1, 1, "proj+0x248 started")?;
    }
    c.set_i32(p, 0x230, 0, "proj+0x230 zone speed")?;
    let zone = if c.i32(p, 0x1c8, "proj+0x1c8 shooter team")? == 1 { zone_at(c, p)? } else { None };
    let pct = zone.unwrap_or(100);
    if c.u8(p, 0x1e4, "proj+0x1e4 arrived")? != 0 {
        if c.u8(p, 0x28c, "proj+0x28c carried")? != 0 {
            return missing("unsupported carried unit (+0x28c)");
        }
        if c.i32(p, DELAY, "proj+0x244 damage delay")? < 1 {
            return Ok(());
        }
        return impact(c, p, pct);
    }
    fly(c, p, zone.is_some(), pct)?;
    if c.i32(p, 0x20c, "proj+0x20c wave")? > 0 {
        let (team, layer) = (c.i32(p, 0x1c8, "proj+0x1c8 team")?, c.i32(p, 0x1e8, "proj+0x1e8 layer")?);
        air_sweeper_wave(c, p, team, layer)?;
    }
    let age = c.i32(p, AGE, "proj+0x240 age")?;
    c.set_i32(p, AGE, age.wrapping_add(0x10), "proj+0x240 age")
}
