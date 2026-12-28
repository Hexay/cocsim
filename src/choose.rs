//! Picks one entry from a sorted list of gathered targets, weighing range, path price and ties.
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, movement_getter};
use super::range::{d2_key, in_range, reach};
use super::vt::{x, y};

/// globals +0x498 TARGET_LIST_SIZE, +0x49c MAX_TARGET_LIST_SIZE, +0x628 EXTRA_TARGET_PATH_COST_PENALTY (<< 9).
pub const G_TARGET_LIST_SIZE: u64 = 0x498;
pub const G_MAX_TARGET_LIST_SIZE: u64 = 0x49c;
pub const G_EXTRA_PATH_PENALTY: u64 = 0x628;
const NONE: i32 = i32::MAX;

pub trait ChooseCalls: Mem {
    fn price(&mut self, mov: Ptr, cand: Ptr) -> R<i32>;
}

fn count(m: &mut impl Mem, list: Ptr) -> R<i32> {
    m.i32(list, 0x14, "list+0x14 count")
}

fn entry(m: &mut impl Mem, list: Ptr, i: i64) -> R<Ptr> {
    let data = m.ptr(list, 0, "list+0 data")?;
    m.ptr(data, (8 * i) as u64, "list data[i]")
}

fn tie(m: &mut impl Mem, list: Ptr) -> R<i32> {
    m.i32(list, 0x10, "list+0x10 tie distance")
}

/// Entry `gid mod n` of the first `n` (the client's sdiv: n = 0 gives the gid itself).
fn spread(m: &mut impl Mem, list: Ptr, owner: Ptr, n: i32) -> R<Ptr> {
    let gid = m.i32(owner, 0x30, "obj+0x30 gid")?;
    let q = if n == 0 { 0 } else { gid.wrapping_div(n) };
    entry(m, list, gid.wrapping_sub(q.wrapping_mul(n)) as i64)
}

pub fn choose(c: &mut impl ChooseCalls, list: Ptr, combat: Ptr) -> R<Ptr> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    // `RandomizeTarget` spreads attackers over the in-range entries that nearly tie with the first.
    if count(c, list)? >= 2 {
        let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
        if c.u8(data, 0x24c, "data+0x24c RandomizeTarget")? != 0 {
            let mut first: Option<(i32, i32)> = None;
            let mut i = 0i64;
            let mut stop = false;
            while i < count(c, list)? as i64 {
                let e = entry(c, list, i)?;
                if e != 0 {
                    if !in_range(c, combat, e, 100)? {
                        break;
                    }
                    let ex = x(c, e)?;
                    match first {
                        None => first = Some((ex, y(c, e)?)),
                        Some((fx, fy)) => {
                            let (dx, dy) = (fx.wrapping_sub(ex), fy.wrapping_sub(y(c, e)?));
                            let t = tie(c, list)?;
                            if dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)) as u32 >= t.wrapping_mul(t) as u32 {
                                stop = true;
                                break;
                            }
                        }
                    }
                }
                i += 1;
            }
            if stop || first.is_some() {
                let e = spread(c, list, owner, i as i32)?;
                if e != 0 {
                    return Ok(e);
                }
            }
        }
    }
    // Without movement, with a single entry, or for flyers and still units, the first entry wins.
    let mov = movement_getter(c, owner)?;
    if mov == 0 || count(c, list)? == 1 || c.u8(mov, 0x199, "mov+0x199 flying")? != 0
        || c.i32(mov, 0xa0, "mov+0xa0 base speed")? < 1
    {
        return entry(c, list, 0);
    }
    let n = c.global_i32(G_TARGET_LIST_SIZE)?;
    if n == c.global_i32(G_MAX_TARGET_LIST_SIZE)? && c.global_i32(G_EXTRA_PATH_PENALTY)? < 1 {
        return legacy(c, list, mov);
    }
    priced(c, list, combat, mov, n)
}

/// Takes the first in-range entry, else the cheapest by path price plus penalty. Entries beyond the list size limit pay
/// an extra penalty per place.
fn priced(c: &mut impl ChooseCalls, list: Ptr, combat: Ptr, mov: Ptr, n: i32) -> R<Ptr> {
    if count(c, list)? < 1 {
        return Ok(0);
    }
    let n64 = n as i64;
    let (mut best, mut best_e, mut max_p, mut ok) = (NONE, 0, 0i32, true);
    let mut i = 0i64;
    while i < count(c, list)? as i64 {
        let e = entry(c, list, i)?;
        if e == 0 {
            i += 1;
            continue;
        }
        if in_range(c, combat, e, 100)? {
            return Ok(e);
        }
        let mut penalty = 0;
        if best != NONE {
            let saved = ok;
            let extra;
            if i < n64 {
                if ok {
                    extra = if movement_getter(c, e)? == 0 { 0 } else { tie(c, list)? };
                } else {
                    extra = 0;
                }
            } else {
                penalty = c.global_i32(G_EXTRA_PATH_PENALTY)?.wrapping_mul((1 - n).wrapping_add(i as i32));
                if penalty >= best {
                    break;
                }
                extra = 0;
            }
            let past = i >= n64;
            let r = reach(c, mov, e)?;
            let key = d2_key(c, combat, e)?;
            let lb = penalty as i64 + best as i64 + extra as i64 + r as i64;
            ok = saved;
            if lb.wrapping_mul(lb) < key as i64 {
                ok &= past;
                i += 1;
                continue;
            }
        }
        let p = c.price(mov, e)?.wrapping_add(penalty);
        if p < best {
            best = p;
            best_e = e;
            ok &= i < n64;
        }
        if i < n64 {
            let moving = movement_getter(c, e)? != 0;
            if moving {
                max_p = max_p.max(p);
            }
            ok &= moving;
        }
        i += 1;
    }
    if ok && best != NONE && max_p != 0 && max_p.wrapping_sub(best) < tie(c, list)? {
        let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
        let k = n.min(count(c, list)?);
        return spread(c, list, owner, k);
    }
    Ok(best_e)
}

/// The variant for an unlimited list size with no penalty: the first in-range entry, else the cheapest.
fn legacy(c: &mut impl ChooseCalls, list: Ptr, mov: Ptr) -> R<Ptr> {
    if count(c, list)? < 1 {
        return Ok(0);
    }
    let owner = c.ptr(mov, 8, "mov+0x8 owner")?;
    let (mut best, mut best_e, mut max_p, mut ok, mut seen) = (NONE, 0, 0i32, true, 0);
    let mut i = 0i64;
    while i < count(c, list)? as i64 {
        let e = entry(c, list, i)?;
        i += 1;
        if e == 0 {
            continue;
        }
        let combat = combat_getter(c, owner)?;
        if combat != 0 && in_range(c, combat, e, 100)? {
            return Ok(e);
        }
        seen += 1;
        let p = c.price(mov, e)?;
        ok &= movement_getter(c, e)? != 0;
        max_p = max_p.max(p);
        if p < best {
            best = p;
            best_e = e;
        }
    }
    if seen > 1 && ok && best != NONE && max_p.wrapping_sub(best) < tie(c, list)? {
        return spread(c, list, owner, seen);
    }
    Ok(best_e)
}
