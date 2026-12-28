//! The Clone spell: each pulse picks an original in the radius that fits the remaining housing budget and places one
//! copy near the spell centre.
use super::area_hit::AreaCalls;
use super::mem::{Mem, Ptr, R, missing};
use super::bunker::housing;
use super::step::DEF_SIEGE;
use super::target_class::target_class;
use super::target_tests::is_hero;
use crate::client_trig::sin1024;

const RADIUS: u64 = 0x170;
const DUP_HOUSING: u64 = 0x160;
const DUP_LIFETIME: u64 = 0x168;
const BUDGET: u64 = 0x1a0;

/// `budget` is what remains after this copy.
#[derive(Clone, Copy, Debug)]
pub struct Copy {
    pub data: Ptr,
    pub lvl: i32,
    pub at: (i32, i32),
    pub life: i32,
    pub budget: i32,
}

/// The arithmetic shift fixes how negative offsets round.
fn sin_shift(deg: i32, v: i32) -> i32 {
    ((sin1024(deg.rem_euclid(360) as u32) * v as i64) >> 10) as i32
}

/// Whether `o` can be cloned within `budget`. Assumed: heroes and sieges are the only excluded combat item types.
pub fn eligible(c: &mut impl Mem, o: Ptr, team: i32, budget: i32, mask: u32) -> R<Option<(Ptr, i32)>> {
    let (mov, hp) = (c.ptr(o, 0x58, "char+0x58 movement")?, c.ptr(o, 0x48, "char+0x48 hitpoint")?);
    if mov == 0 || hp == 0 || c.i32(hp, 0x20, "hp+0x20 hp")? == 0 {
        return Ok(None);
    }
    if (team != 1 && c.i32(hp, 0x14, "hp+0x14 team")? != 0)
        || c.i32(o, 0x144, "char+0x144 wait")? >= 1 || c.i32(o, 0x148, "char+0x148")? >= 1 {
        return Ok(None);
    }
    let data = c.ptr(o, 0x18, "char+0x18 data")?;
    if is_hero(c, o)? || c.def_word(data, DEF_SIEGE, "CharacterData vt+0xc0 == 3")? != 0
        || target_class(c, o)? & mask != 0 {
        return Ok(None);
    }
    let combat = c.ptr(o, 0x40, "char+0x40 combat")?;
    if combat != 0 && c.ptr(combat, 0x4a0, "combat+0x4a0")? != 0 {
        return Ok(None);
    }
    let lvl = c.i32(o, 0x140, "char+0x140 level")?;
    Ok((housing(c, data, lvl)? <= budget).then_some((data, lvl)))
}

fn radius(c: &mut impl AreaCalls, s: Ptr) -> R<i32> {
    let r = c.i32(s, 0x134, "spell+0x134 radius")?;
    if r > 0 {
        return Ok(r);
    }
    let (d, sl) = (c.ptr(s, 0x18, "spell+0x18 data")?, c.i32(s, 0x130, "spell+0x130 level")?);
    Ok(c.level_word(d, RADIUS, sl, "SpellData+0x170 Radius")? as i32)
}

/// Cloneable characters sorted by object id. On the first pulse the budget is still unset, so nothing fits.
pub fn gathered(c: &mut impl AreaCalls, s: Ptr, budget: i32) -> R<Vec<(Ptr, (Ptr, i32))>> {
    let at = (c.i32(s, 0x20, "spell+0x20 x")?, c.i32(s, 0x24, "spell+0x24 y")?);
    let (r, team) = (radius(c, s)?, c.i32(s, 0x150, "spell+0x150 team")?);
    let d = c.ptr(s, 0x18, "spell+0x18 data")?;
    let mask = c.level_word(d, 0x40c, 0, "SpellData+0x40c immunity mask")? as u32;
    let mut found = Vec::new();
    for o in super::grid::characters(c, at, r)? {
        if let Some(e) = eligible(c, o, team, budget, mask)? {
            found.push((c.i32(o, 0x30, "obj+0x30 gid")?, o, e));
        }
    }
    found.sort_by_key(|f| f.0);
    Ok(found.into_iter().map(|f| (f.1, f.2)).collect())
}

/// Returns None when no original fits. `list` holds the originals of earlier pulses, or None when they are unknown.
pub fn clone_pulse(c: &mut (impl AreaCalls + super::astar::AstarCalls), s: Ptr, list: Option<&mut Vec<Ptr>>) -> R<Option<Copy>> {
    let d = c.ptr(s, 0x18, "spell+0x18 data")?;
    let sl = c.i32(s, 0x130, "spell+0x130 level")?;
    let radius = radius(c, s)?;
    let (sx, sy) = (c.i32(s, 0x20, "spell+0x20 x")?, c.i32(s, 0x24, "spell+0x24 y")?);
    let mut budget = c.i32(s, BUDGET, "spell+0x1a0 housing left")?;
    let found = gathered(c, s, budget)?;
    if budget < 0 {
        budget = c.level_word(d, DUP_HOUSING, sl, "SpellData+0x160 DuplicateHousing")? as i32;
        c.set_i32(s, BUDGET, budget, "spell+0x1a0 housing left")?;
    }
    let mut last = (c.ptr(s, 0x188, "spell+0x188 last original")?, c.i32(s, 0x190, "spell+0x190 last level")?);
    let fresh: Vec<_> = found.iter().filter(|f| list.as_ref().is_none_or(|l| !l.contains(&f.0))).copied().collect();
    if let Some(&(_, (data, lvl))) = fresh.last() {
        c.write(s + 0x188, 8, data, "no spell+0x188 last original word")?;
        c.set_i32(s, 0x190, lvl, "no spell+0x190 last level word")?;
    }
    // the tries in order: the list from the copy counter +0x198 on, the last original when it is empty
    let tries: Vec<(Ptr, i32)> = match list {
        Some(l) => {
            l.extend(fresh.iter().map(|f| f.0));
            if let Some(&(_, e)) = fresh.last() {
                last = e;
            }
            let n0 = c.i32(s, 0x198, "spell+0x198 copies")? as usize;
            let mut v = Vec::new();
            for i in 0..l.len() {
                let o = l[(n0 + i) % l.len()];
                v.push((c.ptr(o, 0x18, "char+0x18 data")?, c.i32(o, 0x140, "char+0x140 level")?));
            }
            if v.is_empty() && last.0 != 0 { vec![last] } else { v }
        }
        None => {
            let mut v: Vec<_> = found.iter().map(|f| f.1).chain((last.0 != 0).then_some(last)).collect();
            v.dedup();
            if v.len() > 1 {
                return missing("no recorded originals list +0x170 with mixed originals");
            }
            v
        }
    };
    if tries.is_empty() {
        return Ok(None);
    }
    let level = c.ptr(s, 8, "spell+0x8 level")?;
    // read in 2b: the level clock (after 2d) has not advanced it yet
    let t = c.i32(level, 0x60, "level+0x60 sub-step counter")?;
    let a = t.wrapping_mul(21).wrapping_add(c.i32(s, 0x19c, "spell+0x19c copies")?.wrapping_mul(7));
    let rr = (t % 100) * ((radius * 75) / 100) / 100;
    let at = (sx + sin_shift(a, rr), sy + sin_shift(a + 90, rr));
    for (data, lvl) in tries {
        let h = housing(c, data, lvl)?;
        if budget < h {
            continue;
        }
        let mut at = at;
        if c.def_word(data, 0x230, "CharacterData+0x230 IsFlying")? == 0 {
            // A flyer needs no spot. When a copy cannot be placed, the next original is tried.
            let Some(spot) = super::clone_spot::level_spot(c, level, at)? else { continue };
            at = spot;
        }
        let life = c.level_word(d, DUP_LIFETIME, sl, "SpellData+0x168 DuplicateLifetime")? as i32;
        return Ok(Some(Copy { data, lvl, at, life: life / 64 + 1, budget: budget - h }));
    }
    Ok(None)
}
