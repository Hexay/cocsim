//! Earthquake: each victim loses a share of its max HP that shrinks with every earlier quake hit, and dies below the
//! execute threshold.
use super::area_hit::{layer_ok, targetable};
use super::grid::gather;
use super::hit::{HP, heal_blocked, hit};
use super::mem::{Ptr, R, missing};
use super::object::hitpoint_getter;
use super::projectile_land::ProjCalls;
use super::spell_tick::{lv, radius, scalar};
use super::squad_defer::Squads;
use super::target_class::target_class;
use super::target_tests::{disabled, is_wall};

const QUAKE_HITS: u64 = 0x58;

/// AArch64 `sdiv`: 0 on a zero divisor, MIN / −1 wraps.
pub(super) fn sdiv(a: i32, b: i32) -> i32 {
    if b == 0 { 0 } else { a.wrapping_div(b) }
}

/// The code is 0 for no preference, 2 for walls and 1 for anything else. A wall preference matches wall buildings only.
pub(super) fn prefers(c: &mut impl super::mem::Mem, code: i32, obj: Ptr) -> R<bool> {
    if code == 0 {
        return Ok(false);
    }
    if code != 2 {
        return missing("unsupported spell PreferredTarget class (data +0x2a0 pointer)");
    }
    if c.get_type(obj)? == 1 {
        return crate::bucket::totem(c, obj);
    }
    is_wall(c, obj)
}

/// One quake pulse: the permil of troops and buildings, their sum (its sign tells harm from healing), the immunity
/// mask and the team.
struct Quake {
    troop: i32,
    bld: i32,
    sum: i32,
    mask: u32,
    team: i32,
}

pub fn quake(c: &mut impl ProjCalls, s: Ptr, x: i32, y: i32, team: i32) -> R<()> {
    let r = radius(c, s)?;
    let troop = lv(c, s, 0x118, "SpellData+0x118 TroopDamagePermil")?;
    let bld = lv(c, s, 0x120, "SpellData+0x120 BuildingDamagePermil")?;
    let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
    let q = Quake { troop, bld, sum: troop.wrapping_add(bld.wrapping_mul(2)), mask, team };
    let chars_only = (team == 1 && q.sum > 0) || (team == 0 && q.sum < 0);
    let mut squads = Squads::default();
    for obj in gather(c, (x, y), r, chars_only, true)? {
        if !squads.defer(c, (x, y), troop, team, obj)? {
            victim(c, s, &q, obj, None)?;
        }
    }
    for obj in squads.take() {
        victim(c, s, &q, obj, Some(&mut squads))?;
    }
    Ok(())
}

fn victim(c: &mut impl ProjCalls, s: Ptr, q: &Quake, obj: Ptr, squads: Option<&mut Squads>) -> R<()> {
    let hp = hitpoint_getter(c, obj)?;
    if hp == 0 || c.hp_i32(hp, HP, "hp+0x20 hp")? == 0 {
        return Ok(());
    }
    let pass = if c.i32(hp, 0x14, "hp+0x14 team")? == q.team {
        q.sum == 0 || (q.sum < 0 && !heal_blocked(c, hp)?)
    } else {
        q.sum >= 0
    };
    if !pass || !targetable(c, obj)? || disabled(c, obj)? {
        return Ok(());
    }
    // An immune wall or non-building is skipped, while an immune building still goes on to the layer test.
    let immune = target_class(c, obj)? & q.mask != 0;
    if immune && (c.get_type(obj)? != 0 || is_wall(c, obj)?) || !layer_ok(c, obj, 1)? {
        return Ok(());
    }
    if immune {
        return c.set_i32(hp, 0x124, 10, "hp+0x124 immunity effect timer");
    }
    let permil = match c.get_type(obj)? {
        1 => q.troop,
        0 => q.bld,
        _ => 0,
    };
    if permil == 0 {
        return Ok(());
    }
    if let Some(squads) = squads && !squads.admit(c, obj)? {
        return Ok(());
    }
    let d = damage(c, s, hp, obj, permil)?;
    hit(c, hp, d, 0, 0)?;
    let n = c.i32(hp, QUAKE_HITS, "hp+0x58 quake hits")?.wrapping_add(1);
    c.set_i32(hp, QUAKE_HITS, n, "hp+0x58 quake hits")
}

fn damage(c: &mut impl ProjCalls, s: Ptr, hp: Ptr, obj: Ptr, permil: i32) -> R<i32> {
    let code = scalar(c, s, 0x2a0, "SpellData+0x2a0 PreferredTarget")?;
    let prefer = prefers(c, code, obj)?;
    let max = c.i32(hp, 0x1c, "hp+0x1c max hp")?;
    let hits = lv(c, s, 0x178, "SpellData+0x178 NumberOfHits")?;
    let n = sdiv(c.i32(hp, QUAKE_HITS, "hp+0x58 quake hits")?, hits);
    let base = permil.wrapping_mul(10).wrapping_mul(max) / 10000;
    let (d, floor) = if prefer {
        let pct = scalar(c, s, 0x2a8, "SpellData+0x2a8 PreferredTargetDamageMod")?;
        let k = sdiv(max.wrapping_mul(pct), hits.wrapping_mul(100));
        let d = sdiv(base, n.wrapping_add(1)).wrapping_add(n.wrapping_mul(n).wrapping_mul(k));
        (d, lv(c, s, 0x138, "SpellData+0x138 PreferredDamagePermilMin")?)
    } else {
        (sdiv(base, n << 1 | 1), lv(c, s, 0x130, "SpellData+0x130 DamagePermilMin")?)
    };
    let d = d.max(max.wrapping_mul(floor) / 10000);
    let exec = lv(c, s, 0x128, "SpellData+0x128 ExecuteHealthPermil")?;
    if exec >= 1 {
        let cur = c.hp_i32(hp, HP, "hp+0x20 hp")?;
        if sdiv(cur.wrapping_sub(d).wrapping_mul(1000), max) <= exec {
            return Ok(cur);
        }
    }
    Ok(d)
}
