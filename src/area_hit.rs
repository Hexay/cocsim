//! Area damage: gathering victims, filtering them and applying the hit, including reflection, push and squad deferral.
use super::ability::immunity_check;
use super::reflect::reflects_damage;
use super::leap::blast_push;
use super::bucket::{BucketCalls, prefer_helper};
use super::grid::{Since, gather};
use super::hit::{HP, HitCalls, heal_blocked, hit};
use super::quake::prefers;
use super::spell_status::apply_slow;
use super::squad_defer::Squads;
use super::step::is_siege;
use super::mem::{Ptr, R};
use super::mover::atan2deg;
use super::object::{combat_getter, hitpoint_getter, modifier_lookup, movement_getter};
use super::strike::multipliers;
use super::target_class::target_class;
use super::target_tests::{disabled, hits_both_layers, is_hero, is_wall};
use super::vt::{flies, width};

const TOWN_HALL: i32 = 1_000_001;

pub struct Area {
    pub src_gid: i32,
    pub x: i32,
    pub y: i32,
    pub radius: i32,
    pub damage: i32,
    pub class: Ptr,
    pub class_pct: i32,
    pub team: i32,
    pub layer: i32,
    pub mask: u32,
    pub push: i32,
    /// p15 PushbackTime, p16 PushbackHousingLimit
    pub push_time: i32,
    pub push_limit: i32,
    pub hero_pct: i32,
    pub src: Ptr,
    pub wall_pct: i32,
    pub slow: i32,
    pub cone: i32,
    /// p23 the cone's aim, degrees
    pub aim: i32,
    pub reflect: bool,
    /// p24 HideImmunityVFX
    pub hide_vfx: bool,
}

pub trait AreaCalls: HitCalls + BucketCalls {
    /// The object lists in list order: buildings (pool 3) unless `chars_only`, then characters (pool 0). A radius
    /// gather is grid.rs.
    fn area_objects(&mut self, chars_only: bool) -> R<Vec<Ptr>>;
    /// The character list changes since the grid was sorted (grid.rs).
    fn grid_since(&mut self) -> R<Since>;
    fn slow_add(&mut self, obj: Ptr, pct: i32, ticks: i32, delay: i32) -> R<()>;
    fn shield_add(&mut self, hp: Ptr, pct: i32, ticks: i32) -> R<()>;
}

/// Buildings are always targetable.
pub fn targetable(c: &mut impl HitCalls, obj: Ptr) -> R<bool> {
    if c.get_type(obj)? != 1 {
        return Ok(true);
    }
    Ok(c.i32(obj, 0x144, "char+0x144")? < 1 && c.i32(obj, 0x148, "char+0x148 spawn wait")? < 1)
}

/// (x, y) clamped to the footprint [x, x + 512·W − 1] of `obj` when `box_`, else its +0x20 / +0x24.
fn nearest(c: &mut impl HitCalls, x: i32, y: i32, obj: Ptr, box_: bool) -> R<(i32, i32)> {
    let (px, py) = (c.i32(obj, 0x20, "obj+0x20 x")?, c.i32(obj, 0x24, "obj+0x24 y")?);
    if !box_ {
        return Ok((px, py));
    }
    let w = width(c, obj)?.wrapping_mul(0x200);
    let h = super::vt::height(c, obj)?.wrapping_mul(0x200);
    Ok((x.clamp(px, px.wrapping_add(w - 1).max(px)), y.clamp(py, py.wrapping_add(h - 1).max(py))))
}

/// A victim outside the cone around the aim is spared.
fn off_cone(c: &mut impl HitCalls, a: &Area, obj: Ptr, mov: Ptr) -> R<bool> {
    let (px, py) = nearest(c, a.x, a.y, obj, mov == 0)?;
    let v = (px.wrapping_sub(a.x), py.wrapping_sub(a.y));
    if v == (0, 0) {
        return Ok(false);
    }
    Ok(fold(a.aim.wrapping_sub(atan2deg(v))).abs() > a.cone >> 1)
}

/// Folds degrees into -180..179.
fn fold(d: i32) -> i32 {
    let r = d.rem_euclid(360);
    if r < 180 { r } else { r - 360 }
}

/// A spell as the source only changes how healing picks targets.
pub fn area_hit(c: &mut impl AreaCalls, a: &Area) -> R<()> {
    let chars_only = (a.damage > 0 && a.team == 1) || (a.damage < 0 && a.team == 0);
    let mut squads = Squads::default();
    for obj in gather(c, (a.x, a.y), a.radius, chars_only, true)? {
        if !squads.defer(c, (a.x, a.y), a.damage, a.team, obj)? {
            victim(c, a, obj, None)?;
        }
    }
    for obj in squads.take() {
        victim(c, a, obj, Some(&mut squads))?;
    }
    Ok(())
}

/// A spell's preferred class is a code, anyone else's a data pointer.
pub(super) fn preferred(c: &mut impl AreaCalls, class: Ptr, obj: Ptr) -> R<bool> {
    if class < 0x100 { prefers(c, class as i32, obj) } else { prefer_helper(c, class, obj) }
}

fn victim(c: &mut impl AreaCalls, a: &Area, obj: Ptr, squads: Option<&mut Squads>) -> R<()> {
    let Some((hp, mov)) = filter(c, a, obj)? else { return Ok(()) };
    if let Some(s) = squads && !s.admit(c, obj)? {
        return Ok(());
    }
    let mut d = a.damage;
    if preferred(c, a.class, obj)? {
        d = a.class_pct.wrapping_mul(a.damage) / 100;
    }
    damage_hit(c, a, obj, hp, mov, d)
}

/// Returns a victim's hitpoint and movement, or None when it is spared.
pub(super) fn filter(c: &mut impl AreaCalls, a: &Area, obj: Ptr) -> R<Option<(Ptr, Ptr)>> {
    let hp = hitpoint_getter(c, obj)?;
    if hp == 0 {
        return Ok(None);
    }
    let team = c.i32(hp, 0x14, "hp+0x14 team")?;
    if !targetable(c, obj)? || disabled(c, obj)? || c.hp_i32(hp, HP, "hp+0x20 hp")? == 0 {
        return Ok(None);
    }
    if team == a.team {
        return if a.damage < 1 { heal_victim(c, a, obj, hp) } else { Ok(None) };
    }
    if a.damage < 0 {
        return Ok(None);
    }
    // The class is looked up even without a mask.
    let immune = a.damage >= 1 && a.mask != 0 && a.mask & target_class(c, obj)? != 0;
    if immune && (c.get_type(obj)? != 0 || is_wall(c, obj)?) {
        return Ok(None);
    }
    let mov = movement_getter(c, obj)?;
    if !layer_ok(c, obj, a.layer)? {
        return Ok(None);
    }
    if immune {
        if !a.hide_vfx {
            c.set_i32(hp, 0x124, 10, "hp+0x124 immunity effect timer")?;
        }
        return Ok(None);
    }
    if a.cone > 1 && off_cone(c, a, obj, mov)? {
        return Ok(None);
    }
    Ok(Some((hp, mov)))
}

/// Healing reaches only own-team units that are not sieges, not excluded and not heal-blocked.
fn heal_victim(c: &mut impl AreaCalls, a: &Area, obj: Ptr, hp: Ptr) -> R<Option<(Ptr, Ptr)>> {
    // Buildings do not count as sieges, so a defending Healer's splash heals the buildings under it.
    if c.get_type(obj)? == 1 && is_siege(c, obj)? {
        return Ok(None);
    }
    if a.src != 0 && c.get_type(a.src)? == 7 && c.i32(a.src, 0x150, "spell+0x150 team")? == a.team {
        let mods = modifier_lookup(c, obj)?;
        if mods != 0 && immunity_check(c, mods, 0x5f)? {
            return Ok(None);
        }
    }
    if a.damage < 0 && (a.mask & target_class(c, obj)? != 0 || heal_blocked(c, hp)?) {
        return Ok(None);
    }
    let mov = movement_getter(c, obj)?;
    if !layer_ok(c, obj, a.layer)? {
        return Ok(None);
    }
    if a.cone > 1 && off_cone(c, a, obj, mov)? {
        return Ok(None);
    }
    Ok(Some((hp, mov)))
}

/// A unit outside `layer` is still hit if it belongs to both layers.
pub(super) fn layer_ok(c: &mut impl HitCalls, obj: Ptr, layer: i32) -> R<bool> {
    if movement_getter(c, obj)? == 0 && !flies(c, obj)? {
        return Ok(true);
    }
    let need_both = if flies(c, obj)? { layer == 1 } else { layer == 0 };
    Ok(!need_both || hits_both_layers(c, obj)?)
}

/// From the class-scaled damage `d`: TH % (p20), hero %, the source's multipliers, the hit, reflect, slow, effect,
/// push. The falloff passes p20 = 100 and no slow.
pub(super) fn damage_hit(c: &mut impl AreaCalls, a: &Area, obj: Ptr, hp: Ptr, mov: Ptr, mut d: i32) -> R<()> {
    // Assumed: the percentage applies to the Town Hall (spell column DamageTHPercent).
    if a.wall_pct != 100 && c.get_type(obj)? == 0 {
        let data = c.ptr(obj, 0x18, "obj+0x18 data")?;
        if c.i32(data, 0x18, "BuildingData+0x18 gid")? == TOWN_HALL {
            d = d.wrapping_mul(a.wall_pct) / 100;
        }
    }
    if is_hero(c, obj)? {
        d = d.wrapping_mul(a.hero_pct) / 100;
    }
    let sc = if a.src != 0 { combat_getter(c, a.src)? } else { 0 };
    if sc != 0 {
        d = multipliers(c, sc, d, obj)?;
    }
    hit(c, hp, d, a.src_gid, a.src)?;
    let vc = combat_getter(c, obj)?;
    if a.reflect && vc != 0 {
        reflects_damage(c, vc, a.src, d)?;
    }
    if a.slow > 0 {
        // One full stop for each of the two components.
        for part in [vc, mov] {
            if part != 0 {
                apply_slow(c, obj, a.slow / 64, 0, 100)?;
            }
        }
    }
    // p17 `effect`: vt+0x1d8 on the view +0x10 (render)
    let level = c.ptr(obj, 8, "obj+0x8 level")?;
    if mov != 0 && a.push > 0 && c.u8(level, 0x483, "level+0x483")? == 0 {
        blast_push(c, obj, (a.x, a.y), a.push, a.push_time, a.push_limit)?;
    }
    Ok(())
}
