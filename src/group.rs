//! Group targeting: a unit aims at the weighted centre of the enemy or friendly group it follows.
use super::ability::{fight_with_groups, immunity_check};
use super::fire_aim::set_length;
use super::gather_key::len2;
use super::mem::{Ptr, R, missing};
use super::mover::length;
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::range::level_index;
use super::tick_calls::TickCalls;
use super::vt::{width, x, y};

const MEMBERS: u64 = 0x380;
const PICK: u64 = 0x338;

fn pair(c: &mut impl TickCalls, p: Ptr, off: u64, what: &str) -> R<(i32, i32)> {
    Ok((c.i32(p, off, what)?, c.i32(p, off + 4, what)?))
}

fn set_pair(c: &mut impl TickCalls, p: Ptr, off: u64, v: (i32, i32), what: &str) -> R<()> {
    c.set_i32(p, off, v.0, what)?;
    c.set_i32(p, off + 4, v.1, what)
}

/// A group member's weight in the centre, 1 for anything that is not a character.
pub fn weight(c: &mut impl TickCalls, combat: Ptr, owner: Ptr, m: Ptr) -> R<i32> {
    if c.get_type(m)? != 1 {
        return Ok(1);
    }
    let friendly = friendly_groups(c, combat, owner)?;
    let data = c.ptr(m, 0x18, "obj+0x18 data")?;
    let off = if friendly { 0x310 } else { 0x314 };
    Ok(c.def_word(data, off, "CharacterData+0x310 / +0x314 GroupWeight")? as i32)
}

fn members(c: &mut impl TickCalls, combat: Ptr) -> R<Vec<Ptr>> {
    c.ptr_list(combat, MEMBERS, 0x38c, "combat+0x380 group members")
}

pub fn group_target(c: &mut impl TickCalls, combat: Ptr) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let mov = movement_getter(c, owner)?;
    if mov != 0 && c.i32(mov, 0xa0, "mov+0xa0 base speed")? > 0 {
        return moving(c, combat, owner);
    }
    let mods = modifier_lookup(c, owner)?;
    let wind = c.i32(combat, 0x118, "combat+0x118 wind")?;
    let keep = if mods != 0 && immunity_check(c, mods, 3)? {
        c.wind_up_override(mods)? < wind
    } else {
        let level = c.ptr(owner, 8, "obj+0x8 level")?;
        let bit = (c.i32(combat, 0x2ac, "combat+0x2ac mode mask")? as u32) >> (level_index(c, level)? & 0x1f) & 1;
        let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
        c.i32(data, if bit != 0 { 0x1c } else { 0x18 }, "data+0x18 / +0x1c group wind")? < wind
    };
    if keep {
        let t = c.ptr(combat, PICK, "combat+0x338 group pick")?;
        return if t == 0 { Ok(()) } else { aim_at(c, combat, t) };
    }
    let o = (x(c, owner)?, y(c, owner)?);
    let (mut best, mut bw, mut bd) = (0, 0, 0i32);
    for m in members(c, combat)? {
        if c.get_type(m)? != 1 {
            continue;
        }
        let w = weight(c, combat, owner, m)?;
        let (dx, dy) = (c.i32(m, 0x20, "obj+0x20 x")?.wrapping_sub(o.0), c.i32(m, 0x24, "obj+0x24 y")?.wrapping_sub(o.1));
        let d2 = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
        if bw < w {
            (best, bw, bd) = (m, w, d2);
        } else if w == bw && d2 < bd {
            (best, bd) = (m, d2);
        }
    }
    if best == 0 {
        return Ok(());
    }
    c.write(combat + PICK, 8, best, "+0x338 group pick")?;
    aim_at(c, combat, best)?;
    set_pair(c, combat, 0x390, o, "+0x390 group anchor")
}

/// A stationary unit turns toward a new aim in steps. Re-walking to a far aim is not implemented.
pub fn group_tick(c: &mut impl TickCalls, combat: Ptr) -> R<()> {
    let prev = pair(c, combat, 0x330, "combat+0x330 group aim")?;
    group_target(c, combat)?;
    if c.i32(combat, 0x38c, "combat+0x38c group count")? < 1 {
        return Ok(());
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let heading = c.u8(combat, 0x2a2, "combat+0x2a2 group heading")? != 0;
    let limit = if heading || friendly_groups(c, combat, owner)? {
        c.i32(combat, 0x324, "combat+0x324 group slew")?
    } else {
        let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
        c.i32(data, 0x1b8, "data+0x1b8 group slew")?
    };
    let mov = movement_getter(c, owner)?;
    if mov == 0 || c.i32(mov, 0xa0, "mov+0xa0 base speed")? < 1 {
        let now = pair(c, combat, 0x330, "combat+0x330 group aim")?;
        let d = (now.0.wrapping_sub(prev.0), now.1.wrapping_sub(prev.1));
        let len = length(d);
        let step = set_length(d, 0x1e);
        set_pair(c, combat, 0xa8, step, "+0xa8 group slew")?;
        if len <= limit.wrapping_mul(2) && len > 0x1e {
            set_pair(c, combat, 0x330, (step.0.wrapping_add(prev.0), step.1.wrapping_add(prev.1)), "+0x330 group aim")?;
        }
    }
    if !heading || mov == 0 || c.u8(mov, 0x19c, "mov+0x19c on blocked")? != 0 {
        return Ok(());
    }
    let at = (c.i32(mov, 0x88, "mov+0x88 tile x")? << 8, c.i32(mov, 0x8c, "mov+0x8c tile y")? << 8);
    set_pair(c, combat, 0xa8, at, "+0xa8 group walk point")?;
    let aim = pair(c, combat, 0x330, "combat+0x330 group aim")?;
    if len2(at.0.wrapping_sub(aim.0), at.1.wrapping_sub(aim.1)) < 0x10001 {
        return Ok(());
    }
    missing("unsupported group re-walk (snap to passable and path walk)")
}

pub fn friendly_groups(c: &mut impl TickCalls, combat: Ptr, owner: Ptr) -> R<bool> {
    let hp = hitpoint_getter(c, owner)?;
    if hp != 0 && c.i32(hp, 0x14, "hp+0x14 team")? == 1 {
        return Ok(false);
    }
    let mods = modifier_lookup(c, owner)?;
    if mods != 0 && immunity_check(c, mods, 0x26)? {
        fight_with_groups(c, mods)
    } else {
        Ok(c.u8(combat, 0x2a4, "combat+0x2a4")? != 0)
    }
}

/// +0x330 / +0x334 = the member's +0x20 / +0x24 + vt+0x88·256 (both axes use vt+0x88).
fn aim_at(c: &mut impl TickCalls, combat: Ptr, t: Ptr) -> R<()> {
    let w = width(c, t)? << 8;
    let p = pair(c, t, 0x20, "obj+0x20 position")?;
    set_pair(c, combat, 0x330, (p.0.wrapping_add(w), p.1.wrapping_add(w)), "+0x330 group aim")
}

fn moving(c: &mut impl TickCalls, combat: Ptr, owner: Ptr) -> R<()> {
    if pair(c, combat, 0x398, "combat+0x398 group start")? == (-1, -1) {
        let p = pair(c, owner, 0x20, "obj+0x20 position")?;
        set_pair(c, combat, 0x398, p, "+0x398 group start")?;
    }
    let list = members(c, combat)?;
    if list.is_empty() {
        return Ok(());
    }
    let (mut sx, mut sy, mut sw) = (0i64, 0i64, 0i64);
    for &m in &list {
        let w = weight(c, combat, owner, m)?;
        sx += x(c, m)?.wrapping_mul(w) as i64;
        sy += y(c, m)?.wrapping_mul(w) as i64;
        sw += w as i64;
    }
    if sw < 1 {
        return Ok(());
    }
    let cen = ((sx / sw) as i32, (sy / sw) as i32);
    set_pair(c, combat, 0x330, cen, "+0x330 group aim")?;
    let start = pair(c, combat, 0x398, "combat+0x398 group start")?;
    let v = set_length((start.0.wrapping_sub(cen.0), start.1.wrapping_sub(cen.1)), 0xc00);
    let pulled = (v.0.wrapping_add(cen.0), v.1.wrapping_add(cen.1));
    let half = (x(c, owner)?.wrapping_add(pulled.0) / 2, y(c, owner)?.wrapping_add(pulled.1) / 2);
    set_pair(c, combat, 0x390, half, "+0x390 group anchor")?;
    if c.u8(combat, 0x2a2, "combat+0x2a2 group heading")? == 0 {
        return Ok(());
    }
    let (mut hx, mut hy, mut hw) = (0i64, 0i64, 0i64);
    for &m in &list {
        let w = weight(c, combat, owner, m)?;
        let mc = combat_getter(c, m)?;
        let t = if mc == 0 { 0 } else { c.ptr(mc, 0x28, "combat+0x28 target")? };
        if t == 0 {
            continue;
        }
        let d = ((x(c, t)?.wrapping_sub(x(c, m)?)), y(c, t)?.wrapping_sub(y(c, m)?));
        let h = set_length(d, 0x200);
        set_pair(c, combat, 0xa8, h, "+0xa8 group heading")?;
        hw += w as i64;
        hx += h.0 as i64 * w as i64;
        hy += h.1 as i64 * w as i64;
    }
    if hw < 1 {
        return Ok(());
    }
    let h = set_length(((hx / hw) as i32, (hy / hw) as i32), 0x200);
    set_pair(c, combat, 0xa8, h, "+0xa8 group heading")?;
    set_pair(c, combat, 0x330, (cen.0.wrapping_sub(h.0), cen.1.wrapping_sub(h.1)), "+0x330 group aim")
}
