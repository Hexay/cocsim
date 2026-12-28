//! The distance key that ranks a target candidate. None means the search radius rules it out.
use super::mem::{Mem, Ptr, R};
use super::object::movement_getter;
use super::vt::{box_point, dist2, flies, inset, width, x, y};

pub const G_MORE_PRECISE: u64 = 0x309;
pub const G_MOVING_SIMPLE: u64 = 0x30a;
const G_MINER_RAND_P: u64 = 0x3f4;
const G_SEARCH_RADIUS: u64 = 0x94;

pub trait KeyCalls: Mem {
    fn rand(&mut self, state: Ptr, n: i32) -> R<i32>;
    fn anchor_pos(&mut self, mov: Ptr, anchor: Ptr) -> R<(i32, i32)> where Self: Sized;
}

/// Approximate length: the longer side plus 53/128 of the shorter.
pub fn octile(dx: i32, dy: i32) -> i32 {
    let (a, b) = (dx.wrapping_abs(), dy.wrapping_abs());
    a.max(b).wrapping_add((a.min(b).wrapping_mul(0x35) as u32 >> 7) as i32)
}

pub fn len2(dx: i32, dy: i32) -> i32 {
    if (dx.wrapping_sub(0xb505) as u32) < 0xfffe_95f7 || (dy.wrapping_sub(0xb505) as u32) <= 0xfffe_95f6 {
        return i32::MAX;
    }
    let (xx, yy) = (dx.wrapping_mul(dx), dy.wrapping_mul(dy));
    if (xx as u32 ^ 0x7fff_ffff) <= yy as u32 { i32::MAX } else { yy.wrapping_add(xx) }
}

fn coarse(m: &mut impl Mem, owner: Ptr, c: Ptr) -> R<i32> {
    let dx = x(m, c)?.wrapping_sub(x(m, owner)?) >> 9;
    let dy = y(m, c)?.wrapping_sub(y(m, owner)?) >> 9;
    Ok(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)))
}

pub fn base_key(m: &mut impl Mem, combat: Ptr, c: Ptr, simple: bool) -> R<i32> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    if m.global_u8(G_MORE_PRECISE)? == 0 || (simple && movement_getter(m, owner)? != 0) {
        return coarse(m, owner, c);
    }
    if m.global_u8(0x5ad)? == 0 && flies(m, owner)? && m.get_type(c)? == 0 {
        let o = octile(x(m, owner)?.wrapping_sub(x(m, c)?), y(m, owner)?.wrapping_sub(y(m, c)?));
        let k = o.wrapping_add(inset(m, c)?.wrapping_sub(width(m, c)?) << 8).max(0);
        return Ok(k.wrapping_mul(k));
    }
    if flies(m, owner)? || m.get_type(c)? == 1 {
        return dist2(m, owner, c);
    }
    let (ox, oy) = (x(m, owner)?, y(m, owner)?);
    let (qx, qy) = box_point(m, ox, oy, c)?;
    m.set_i32(combat, 0xa8, qx, "combat+0xa8 aim")?;
    m.set_i32(combat, 0xac, qy, "combat+0xac aim")?;
    let (dx, dy) = (qx.wrapping_sub(ox), qy.wrapping_sub(oy));
    Ok(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)))
}

/// A tunnelling unit with shots left gets a random reduction of the key.
fn miner_noise(c: &mut impl KeyCalls, combat: Ptr, key: i32) -> R<i32> {
    let p = c.global_i32(G_MINER_RAND_P)?;
    if p < 1 {
        return Ok(key);
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if c.get_type(owner)? != 1 {
        return Ok(key);
    }
    let mov = movement_getter(c, owner)?;
    if mov == 0 || c.u8(mov, 0x198, "mov+0x198 tunnelling")? == 0 {
        return Ok(key);
    }
    let odata = c.ptr(owner, 0x18, "obj+0x18 data")?;
    if c.def_word(odata, 0x3e0, "CharacterData+0x3e0 AvoidNoise")? != 0 || c.i32(combat, 0x110, "combat+0x110")? < 1 {
        return Ok(key);
    }
    let prod = key as i64 * -1_374_389_535;
    let step = ((prod >> 37) as i32).wrapping_add((prod as u64 >> 63) as i32);
    let r = c.rand(combat + 0x26c, p)?;
    Ok(r.wrapping_mul(step).wrapping_add(key))
}

/// Searches around the movement anchor if there is one, else around the owner. Stores the offset as the aim.
fn in_search_radius(m: &mut impl KeyCalls, combat: Ptr, c: Ptr) -> R<bool> {
    let r = m.i32(combat, 0x90, "combat+0x90 search radius")?;
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    if r < 1 || movement_getter(m, owner)? == 0 {
        return Ok(true);
    }
    let mov = movement_getter(m, owner)?;
    let anchor = m.ptr(mov, 0x168, "mov+0x168 anchor")?;
    let from = if anchor != 0 { m.anchor_pos(mov, anchor)? } else { (x(m, owner)?, y(m, owner)?) };
    let dx = x(m, c)?.wrapping_sub(from.0);
    m.set_i32(combat, 0xa8, dx, "combat+0xa8")?;
    let dy = y(m, c)?.wrapping_sub(from.1);
    m.set_i32(combat, 0xac, dy, "combat+0xac")?;
    let lim = if anchor != 0 {
        r << 9
    } else {
        let g = m.global_i32(G_SEARCH_RADIUS)? << 9;
        let odata = m.ptr(owner, 0x18, "obj+0x18 data")?;
        if m.get_type(owner)? == 1 && m.def_word(odata, 0x438, "CharacterData+0x438")? > 0 { r << 9 } else { g }
    };
    Ok(len2(dx, dy) <= lim.wrapping_mul(lim))
}

pub fn gather_key(c: &mut impl KeyCalls, combat: Ptr, cand: Ptr, simple: bool) -> R<Option<i32>> {
    let key = base_key(c, combat, cand, simple)?;
    let key = miner_noise(c, combat, key)?;
    Ok(if in_search_radius(c, combat, cand)? { Some(key) } else { None })
}
