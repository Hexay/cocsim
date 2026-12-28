//! The Air Sweeper's wave: it pushes air units back and applies movement boosts or slows.
use super::ability::immunity_check;
use super::area_hit::{layer_ok, targetable};
use super::fire_aim::set_length;
use super::grid::characters;
use super::mem::{Mem, Ptr, R, missing};
use super::mover::{atan2deg, length};
use super::object::{hitpoint_getter, modifier_lookup, movement_getter};
use super::projectile_land::{ProjCalls, unit_impact};
use super::step::hash;
use super::target_tests::{dashing, disabled};
use super::vt::angle_norm;

const VEC: u64 = 0x178;
const CENTRE: u64 = 0x224;
const HIT_ONCE: u64 = 0x290;

fn pair(m: &mut impl Mem, b: Ptr, off: u64, what: &str) -> R<(i32, i32)> {
    Ok((m.i32(b, off, what)?, m.i32(b, off + 4, what)?))
}

fn set_pair(m: &mut impl Mem, b: Ptr, off: u64, v: (i32, i32), what: &str) -> R<()> {
    m.set_i32(b, off, v.0, what)?;
    m.set_i32(b, off + 4, v.1, what)
}

/// C `a / b` guarded by the client's `b != 0 ? … : 0`.
fn div0(a: i32, b: i32) -> i32 {
    if b == 0 { 0 } else { a.wrapping_div(b) }
}

fn sq(dx: i32, dy: i32) -> u32 {
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32
}

/// `team` is the shooter's team and `side` the target layer.
pub fn air_sweeper_wave(c: &mut impl ProjCalls, p: Ptr, team: i32, side: i32) -> R<()> {
    let pos = pair(c, p, 0x20, "obj+0x20 position")?;
    let centre = pair(c, p, CENTRE, "proj+0x224 wave centre")?;
    let v = (pos.0.wrapping_sub(centre.0), pos.1.wrapping_sub(centre.1));
    set_pair(c, p, VEC, v, "proj+0x178 vector")?;
    let r = length(v);
    let min_r = c.i32(p, 0x21c, "proj+0x21c wave min range")?;
    if r < min_r {
        return Ok(());
    }
    let strength = c.i32(p, 0x20c, "proj+0x20c wave")?;
    let max_r = c.i32(p, 0x220, "proj+0x220 wave max range")?;
    let slow_ticks = c.i32(p, 0x204, "proj+0x204 wave slow time")?;
    let slow = c.i32(p, 0x200, "proj+0x200 wave slow")?;
    let band = if r.wrapping_sub(0x200) <= min_r { min_r } else { r.wrapping_sub(0x200) };
    let half = half_arc(c, p, pos, max_r, min_r)?;
    let victims = characters(c, centre, r.wrapping_add(1))?;
    if victims.is_empty() {
        return Ok(());
    }
    let left = max_r.wrapping_sub(r);
    let slow_time = div0(slow_ticks.wrapping_mul(left), max_r.wrapping_shl(4));
    let slow = div0(slow.wrapping_mul(left), max_r);
    for obj in victims {
        let Some(mov) = victim(c, obj, team, side)? else { continue };
        let at = pair(c, obj, 0x20, "obj+0x20 position")?;
        let (mut dx, dy) = (at.0.wrapping_sub(centre.0), at.1.wrapping_sub(centre.1));
        let d2 = sq(dx, dy);
        if d2 > r.wrapping_mul(r) as u32 || d2 < band.wrapping_mul(band) as u32 {
            continue;
        }
        if at == centre {
            dx = 1;
        }
        // `length` here is the value before any rescaling.
        let d = length((dx, dy));
        let dir = set_length((dx, dy), 0x200);
        set_pair(c, p, VEC, dir, "proj+0x178 vector")?;
        let max_r = c.i32(p, 0x220, "proj+0x220 wave max range")?;
        let bearing = angle_norm(atan2deg(dir));
        let facing = angle_norm(c.i32(p, 0x210, "proj+0x210 wave facing")?);
        if angle_norm(bearing.wrapping_sub(facing)).unsigned_abs() >= half {
            continue;
        }
        let push = (max_r.wrapping_sub(d).wrapping_mul(100).wrapping_add(0x6400) / 0x200).min(strength);
        let id = c.i32(p, 0x30, "proj+0x30 id")?;
        leap(c, mov, dir, push, 0x2ee, id)?;
        if slow != 0 {
            boost_slot(c, mov, slow, slow_time, 4)?;
        }
        if c.hit_once(p, obj)? {
            continue;
        }
        let dmg = c.i32(p, 0x198, "proj+0x198 damage")?;
        unit_impact(c, p, obj, dmg)?;
        c.hit_once_add(p, obj)?;
    }
    Ok(())
}

/// Half the arc in degrees (u32): Arc +0x214 narrowed by Arc·X/Expand (+0x218) when that lies in [0, Arc], over the
/// distance X = max range − |pos − aim| left to travel; 0 once X < min range.
fn half_arc(c: &mut impl ProjCalls, p: Ptr, pos: (i32, i32), max_r: i32, min_r: i32) -> R<u32> {
    let aim = pair(c, p, 0x170, "proj+0x170 aim")?;
    let v = (pos.0.wrapping_sub(aim.0 >> 3), pos.1.wrapping_sub(aim.1 >> 3));
    set_pair(c, p, VEC, v, "proj+0x178 vector")?;
    let x = max_r.wrapping_sub(length(v));
    if x < min_r {
        return Ok(0);
    }
    let mut arc = c.i32(p, 0x214, "proj+0x214 wave arc")?.wrapping_shl(9) / 100;
    let expand = c.i32(p, 0x218, "proj+0x218 wave expand")?.wrapping_shl(9) / 100;
    let t = div0(arc.wrapping_mul(x), expand);
    if t >= 0 && t <= arc {
        arc = t;
    }
    let deg = div0(arc.wrapping_mul(18000), x.wrapping_mul(0x13a)) as u32;
    Ok(deg.min(0xb4) >> 1)
}

/// The per-victim filter: its movement when it can be swept (moving, enabled, targetable, not the shooter's team,
/// on the swept layer or hit by both, no active ability 0x3d).
fn victim(c: &mut impl ProjCalls, obj: Ptr, team: i32, side: i32) -> R<Option<Ptr>> {
    let mov = movement_getter(c, obj)?;
    if mov == 0 || disabled(c, obj)? || !targetable(c, obj)? {
        return Ok(None);
    }
    let hp = hitpoint_getter(c, obj)?;
    if hp != 0 && c.i32(hp, 0x14, "hp+0x14 team")? == team {
        return Ok(None);
    }
    if !layer_ok(c, obj, side)? {
        return Ok(None);
    }
    let mods = modifier_lookup(c, obj)?;
    if mods != 0 && immunity_check(c, mods, 0x3d)? {
        return Ok(None);
    }
    Ok(Some(mov))
}

/// `obj` in the hit-once list [proj +0x290] {data +0, capacity +8, count +0xc}.
pub fn hit_once_has(c: &mut impl Mem, p: Ptr, obj: Ptr) -> R<bool> {
    let list = c.ptr(p, HIT_ONCE, "proj+0x290 hit-once list")?;
    Ok(c.ptr_list(list, 0, 0xc, "hit-once list")?.contains(&obj))
}

/// The append to the hit-once list.
pub fn hit_once_push(c: &mut impl Mem, p: Ptr, obj: Ptr) -> R<()> {
    let list = c.ptr(p, HIT_ONCE, "proj+0x290 hit-once list")?;
    let n = c.i32(list, 0xc, "hit-once list count")?;
    if n == c.i32(list, 8, "hit-once list capacity")? {
        return missing("unsupported hit-once list growth");
    }
    let data = c.ptr(list, 0, "hit-once list data")?;
    c.write(data + 8 * n as u64, 8, obj, "hit-once list entry")?;
    c.set_i32(list, 0xc, n.wrapping_add(1), "hit-once list count")
}

/// One push per projectile id. A push is added to a leap already in flight.
pub fn leap(m: &mut impl Mem, mov: Ptr, dir: (i32, i32), push: i32, ms: i32, id: i32) -> R<bool> {
    if push < 1 {
        return Ok(false);
    }
    let pm = m.ptr(mov, 0x18, "mov+0x18 P owner")?;
    if pm == 0 || m.i32(pm, 0x160, "mov+0x160")? > 0 || m.u8(pm, 0x19a, "mov+0x19a no-clip")? != 0 {
        return Ok(false);
    }
    let owner = m.ptr(pm, 8, "mov+0x8 owner")?;
    if m.get_type(owner)? == 1 {
        let data = m.ptr(owner, 0x18, "obj+0x18 data")?;
        if m.def_word(data, 0x233, "CharacterData+0x233 IsTotem")? != 0 {
            return Ok(false);
        }
    }
    if dashing(m, owner)? {
        return Ok(false);
    }
    if id != 0 {
        for k in 0..3 {
            if m.i32(mov, 0x34 + 4 * k, "mov+0x34 sweep ids")? == id {
                return Ok(false);
            }
        }
        let mut slot = None;
        for k in [2u64, 1, 0] {
            if m.i32(mov, 0x40 + 4 * k, "mov+0x40 sweep timers")? == 0 {
                slot = Some(k);
                break;
            }
        }
        let Some(slot) = slot else { return Ok(false) };
        m.set_i32(mov, 0x40 + 4 * slot, 0x5dc, "mov+0x40 sweep timer")?;
        m.set_i32(mov, 0x34 + 4 * slot, id, "mov+0x34 sweep id")?;
    }
    let hx = hash(m, owner, 100)? & 0x7f;
    let hy = hash(m, owner, 200)? & 0x7f;
    let pos = pair(m, mov, 0x70, "mov+0x70 position")?;
    let rem = m.i32(mov, 0x5c, "mov+0x5c leap remaining")?;
    let (t, base) = if rem < 1 { (ms, pos) } else { (rem.wrapping_add(ms), pair(m, mov, 0x54, "mov+0x54 leap end")?) };
    m.write(mov + 0x64, 1, 0, "mov+0x64 leap over")?;
    m.set_i32(mov, 0x5c, t.wrapping_sub(0x10), "mov+0x5c leap remaining")?;
    m.set_i32(mov, 0x60, t, "mov+0x60 leap time")?;
    set_pair(m, mov, 0x4c, pos, "mov+0x4c leap start")?;
    let off = |d: i32, h: i32| push.wrapping_mul(2).wrapping_mul(h.wrapping_add(d).wrapping_sub(0x3f)) >> 8;
    let end = (base.0.wrapping_add(off(dir.0, hx)), base.1.wrapping_add(off(dir.1, hy)));
    set_pair(m, mov, 0x54, end, "mov+0x54 leap end")?;
    Ok(true)
}

/// Slots 0 to 2 are boosts and the larger wins. Slots 3 to 5 are slows, floored at -100, and the smaller wins. Equal
/// values keep the longer timer.
pub fn boost_slot(m: &mut impl Mem, mov: Ptr, value: i32, time: i32, slot: u32) -> R<()> {
    let (v_off, t_off) = (0xf8 + 4 * slot as u64, 0xe0 + 4 * slot as u64);
    let value = if slot < 3 {
        if value < 1 {
            return Ok(());
        }
        value
    } else {
        if value >= 0 {
            return Ok(());
        }
        value.max(-100)
    };
    let cur = m.i32(mov, v_off, "mov+0xf8 boost slot")?;
    let wins = if slot < 3 { cur < value } else { value < cur };
    if wins {
        m.set_i32(mov, v_off, value, "mov+0xf8 boost slot")?;
        return m.set_i32(mov, t_off, time, "mov+0xe0 boost timer");
    }
    if cur == value && m.i32(mov, t_off, "mov+0xe0 boost timer")? < time {
        m.set_i32(mov, t_off, time, "mov+0xe0 boost timer")?;
    }
    Ok(())
}
