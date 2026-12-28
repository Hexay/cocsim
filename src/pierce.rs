//! Piercing projectiles: each sub-step every enemy in the hitbox is hit once, small ground units may be thrown out, and
//! the shot ends at its object or building hit limit.
use super::area_hit::targetable;
use super::grid::gather;
use super::fire_aim::set_length;
use super::hit::HP;
use super::mem::{Ptr, R};
use super::object::{combat_getter, hitpoint_getter, movement_getter};
use super::pierce_geom::{V, add, boxes_overlap, point_in_box, point_in_rectangle, rect_box_overlap, sub};
use super::pierce_victim::{
    PUSH, count_group, eject, group_hits, group_index, pair, pierce_group_limit, push, reduction, set_pair,
    stateless_hash,
};
use super::projectile_land::{ProjCalls, unit_impact};
use super::run_list::grow;
use super::target_tests::{disabled, hits_both_layers, is_hero, is_wall};
use super::vt::{flies, height, width, x, y};

const AIM: u64 = 0x170;
const POS: u64 = 0x24c;
const HIT_LIST: u64 = 0x290;

/// The scan's locals: point, hitbox, damage; `d` / `q` (dir and its perpendicular) persist across candidates.
struct Scan {
    def: Ptr,
    at: V,
    d: V,
    q: V,
    axis: bool,
    w: i32,
    hw: i32,
    r: i32,
    circle: u32,
    team: i32,
    dmg: i32,
}

/// The low bound wins when the range is inverted (tested last).
fn clamp(v: i32, lo: i32, hi: i32) -> i32 {
    if v <= lo { lo } else if hi <= v { hi } else { v }
}

/// `pct` is the zone damage percent, 100 outside a zone.
pub fn pierce_scan(c: &mut impl ProjCalls, p: Ptr, pct: i32) -> R<()> {
    let (mut s, reach) = scan(c, p, pct)?;
    // A defense shot gathers only characters.
    for obj in gather(c, s.at, reach.wrapping_add(1), s.team == 1, true)? {
        if candidate(c, p, &mut s, obj)? {
            return Ok(());
        }
    }
    Ok(())
}

/// Rebuilds the unrecorded hit-once list of a projectile loaded mid-flight from the enemies it overlapped one step
/// back. Ejected units are not told apart.
pub fn hit_before(c: &mut impl ProjCalls, p: Ptr) -> R<Vec<Ptr>> {
    if c.i32(p, 0x240, "proj+0x240 age")? < 1 {
        return Ok(Vec::new());
    }
    let (mut s, reach) = scan(c, p, 100)?;
    let (pos, step) = (pair(c, p, POS, "proj+0x24c position")?, pair(c, p, PUSH, "proj+0x178 step")?);
    s.at = (pos.0.wrapping_sub(step.0) >> 3, pos.1.wrapping_sub(step.1) >> 3);
    let mut out = Vec::new();
    for obj in gather(c, s.at, reach.wrapping_add(1), s.team == 1, true)? {
        if eligible(c, p, &mut s, obj)?.is_some() {
            out.push(obj);
        }
    }
    Ok(out)
}

/// The scan's locals at the projectile's position, and the search reach.
fn scan(c: &mut impl ProjCalls, p: Ptr, pct: i32) -> R<(Scan, i32)> {
    let def = c.ptr(p, 0x18, "proj+0x18 data")?;
    let aim = pair(c, p, AIM, "proj+0x170 aim")?;
    let start = pair(c, p, 0x224, "proj+0x224 launch position")?;
    let d = set_length(sub((aim.0 >> 3, aim.1 >> 3), start), 0x200);
    let r = c.i32(p, 0x238, "proj+0x238 pierce radius")?;
    let w = c.i32(def, 0xcc, "ProjectileData+0xcc PenetratingHitBoxWidth")?;
    let hw = w / 2;
    let (hw2, r2) = (hw.wrapping_mul(hw), r.wrapping_mul(r));
    let reach = if w > 1 { crate::geom::isqrt(r2.wrapping_add(hw2) as i64) as i32 } else { r };
    let team = c.i32(p, 0x1c8, "proj+0x1c8 team")?;
    let dmg = c.i32(p, 0x198, "proj+0x198 damage")?.wrapping_mul(pct) / 100;
    // A projectile has no footprint.
    let at = pair(c, p, 0x20, "obj+0x20 position")?;
    let s = Scan {
        def, at, d, q: (d.1.wrapping_neg(), d.0), axis: d.0 == 0 || d.1 == 0, w, hw, r,
        circle: hw2.max(r2) as u32, team, dmg,
    };
    Ok((s, reach))
}

/// The candidate tests up to the hitbox: Some((hitpoint, movement)) when `obj` is in it.
fn eligible(c: &mut impl ProjCalls, p: Ptr, s: &mut Scan, obj: Ptr) -> R<Option<(Ptr, Ptr)>> {
    let hp = hitpoint_getter(c, obj)?;
    let hidden = disabled(c, obj)?;
    if hp == 0 || hidden || c.hp_i32(hp, HP, "hp+0x20 hp")? < 1 || c.i32(hp, 0x14, "hp+0x14 team")? == s.team {
        return Ok(None);
    }
    let combat = combat_getter(c, obj)?;
    if combat != 0 && (c.i32(combat, 0x278, "combat+0x278")? >= 1 || c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0) {
        return Ok(None);
    }
    if !targetable(c, obj)? {
        return Ok(None);
    }
    let mov = movement_getter(c, obj)?;
    if !layer_ok(c, p, obj)? || !in_hitbox(c, s, obj, mov)? {
        return Ok(None);
    }
    Ok(Some((hp, mov)))
}

/// Returns true when the object hit limit ends the scan.
fn candidate(c: &mut impl ProjCalls, p: Ptr, s: &mut Scan, obj: Ptr) -> R<bool> {
    let Some((hp, mov)) = eligible(c, p, s, obj)? else {
        return Ok(false);
    };
    let is_char = c.get_type(obj)? == 1;
    let (group, tracked) = if !is_char {
        (-1, false)
    } else {
        let group = c.i32(obj, 0x1f0, "char+0x1f0 group")?;
        let limit = pierce_group_limit(c, obj)?;
        if limit < 1 {
            (group, false)
        } else {
            if let Some(i) = group_index(c, p, group)? {
                if limit <= group_hits(c, p, i)? {
                    return Ok(false);
                }
            }
            (group, true)
        }
    };
    if is_char && c.i32(hp, 0x1c, "hp+0x1c max hp")? <= s.dmg && !flies(c, obj)? && !is_hero(c, obj)?
        && c.i32(s.def, 0xd4, "ProjectileData+0xd4 MaxHitObjects")? != 1 {
        let red = reduction(c, hp)?;
        if red < 1 {
            let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
            if c.def_word(data, 0x118, "CharacterData+0x118 SecondaryTroop")? == 0 {
                let salt = c.i32(obj, 0x30, "obj+0x30 gid")?;
                let v = eject_vector(s, stateless_hash(c, p, salt)? as u8);
                set_pair(c, p, PUSH, v, "proj+0x178 eject vector")?;
                if eject(c, obj, v)? && tracked {
                    count_group(c, p, group)?;
                }
                return Ok(false);
            }
        } else if red >= 100 {
            return Ok(false);
        }
    }
    let list = c.ptr(p, HIT_LIST, "proj+0x290 hit-once list")?;
    if c.ptr_list(list, 0, 0xc, "hit-once list")?.contains(&obj) {
        return Ok(false);
    }
    if mov != 0 && c.i32(p, 0x1ec, "proj+0x1ec push")? > 0 {
        set_pair(c, p, PUSH, s.d, "proj+0x178 push vector")?;
        push(c, p, obj, false)?;
    }
    unit_impact(c, p, obj, s.dmg)?;
    let list = c.ptr(p, HIT_LIST, "proj+0x290 hit-once list")?;
    let n = c.i32(list, 0xc, "hit-once list count")?;
    if n == c.i32(list, 8, "hit-once list capacity")? {
        grow(c, list, n, "hit-once list")?;
    }
    let data = c.ptr(list, 0, "hit-once list data")?;
    c.write(data.wrapping_add(8 * n as u64), 8, obj, "hit-once list entry")?;
    c.set_i32(list, 0xc, n + 1, "hit-once list count")?;
    if tracked {
        count_group(c, p, group)?;
    }
    let max_objects = c.i32(s.def, 0xd4, "ProjectileData+0xd4 MaxHitObjects")?;
    if max_objects > 0 && max_objects <= c.i32(list, 0xc, "hit-once list count")? {
        end_shot(c, p)?;
        return Ok(true);
    }
    let max_buildings = c.i32(s.def, 0xd0, "ProjectileData+0xd0 MaxHitBuildings")?;
    if max_buildings > 0 {
        let mut hits = c.i32(p, 0x298, "proj+0x298 building hits")?;
        if c.get_type(obj)? == 0 && !is_wall(c, obj)? {
            hits = hits.wrapping_add(1);
            c.set_i32(p, 0x298, hits, "proj+0x298 building hits")?;
        }
        if max_buildings <= hits {
            end_shot(c, p)?;
        }
    }
    Ok(false)
}

/// The aim becomes the position, so the flight step treats the shot as arrived.
fn end_shot(c: &mut impl ProjCalls, p: Ptr) -> R<()> {
    let pos = pair(c, p, POS, "proj+0x24c position")?;
    set_pair(c, p, AIM, pos, "proj+0x170 aim (pierce end)")
}

/// Layer proj+0x1e8: 1 spares a flyer unless vt+0x178; 0 hits only flyers and vt+0x178 objects.
pub(super) fn layer_ok(c: &mut impl ProjCalls, p: Ptr, obj: Ptr) -> R<bool> {
    let layer = c.i32(p, 0x1e8, "proj+0x1e8 layer")?;
    if layer == 1 && flies(c, obj)? && !hits_both_layers(c, obj)? {
        return Ok(false);
    }
    Ok(layer != 0 || flies(c, obj)? || hits_both_layers(c, obj)?)
}

/// Point (movers: +0x20 / +0x24; else the scan point clamped to the footprint), then d² ≤ max(hw², r²) for a
/// narrow hitbox (W < 2), else d² ≤ hw² or the hitbox (axis box or rectangle ± d ± q) against the object.
fn in_hitbox(c: &mut impl ProjCalls, s: &mut Scan, obj: Ptr, mov: Ptr) -> R<bool> {
    let o = pair(c, obj, 0x20, "obj+0x20 position")?;
    let pt = if mov == 0 {
        let (wx, hy) = (width(c, obj)?.wrapping_mul(0x200), height(c, obj)?.wrapping_mul(0x200));
        (clamp(s.at.0, o.0, o.0.wrapping_add(wx).wrapping_sub(1)), clamp(s.at.1, o.1, o.1.wrapping_add(hy).wrapping_sub(1)))
    } else {
        o
    };
    let dd = sub(pt, s.at);
    let d2 = (dd.1.wrapping_mul(dd.1) as u32).wrapping_add(dd.0.wrapping_mul(dd.0) as u32);
    if s.w < 2 {
        return Ok(d2 <= s.circle);
    }
    if d2 <= s.hw.wrapping_mul(s.hw) as u32 {
        return Ok(true);
    }
    let ctr = (x(c, obj)?, y(c, obj)?);
    if s.axis {
        let half = if s.d.0 != 0 { (s.hw, s.r) } else { (s.r, s.hw) };
        let (lo, hi) = (sub(s.at, half), add(s.at, half));
        if mov != 0 {
            return Ok(point_in_box(lo, hi, ctr));
        }
        let (blo, bhi) = footprint(c, obj, ctr)?;
        return Ok(boxes_overlap(lo, hi, blo, bhi));
    }
    s.d = set_length(s.d, s.hw);
    s.q = set_length(s.q, s.r);
    let (back, fwd) = (sub(s.at, s.d), add(s.at, s.d));
    let rect = [sub(back, s.q), sub(fwd, s.q), add(back, s.q), add(fwd, s.q)];
    if mov != 0 {
        return Ok(point_in_rectangle(rect[0], rect[1], rect[2], ctr));
    }
    let (blo, bhi) = footprint(c, obj, ctr)?;
    Ok(rect_box_overlap(rect, blo, bhi))
}

/// The footprint box: centre ± size·256.
fn footprint(c: &mut impl ProjCalls, obj: Ptr, ctr: V) -> R<(V, V)> {
    let f = (width(c, obj)?.wrapping_mul(0x100), height(c, obj)?.wrapping_mul(0x100));
    Ok((sub(ctr, f), add(ctr, f)))
}

/// One of three directions, picked by the hash byte.
fn eject_vector(s: &Scan, h: u8) -> V {
    let (d, q) = (s.d, s.q);
    if h >= 0xab {
        (q.0.wrapping_add(d.0 >> 2), q.1.wrapping_add(d.1 >> 2))
    } else if h < 0x56 {
        ((d.0 >> 2).wrapping_sub(q.0), (d.1 >> 2).wrapping_sub(q.1))
    } else {
        d
    }
}
