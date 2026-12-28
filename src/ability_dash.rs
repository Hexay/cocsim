//! The forced movement an ability starts on activation: it picks the dash direction and length, resets movement, and
//! makes attackers lose track of the dasher.
use super::attach_follow::character_heading;
use super::destruction::DestructionCalls;
use super::fire_aim::{rotate, set_length};
use super::leap::leap_end_wind_reset;
use super::mem::{Ptr, R, missing};
use super::mover::{atan2deg, length};
use super::object::{combat_getter, hp_0_test, movement_getter};
use super::object_removed::projectile_removed;
use super::override_start::override_start;
use super::path_plan::PlanCalls;
use super::projectile_land::ProjCalls;
use super::spell_recall::hold;
use super::target_forget::ForgetCalls;
use super::target_tests::dashing;
use super::vt;

const PET: i32 = 0x48;
/// The map centre (0x3200 u) and the edge margin (2 tiles).
const CENTRE: i32 = 0x3200;
const MARGIN: i32 = 0x400;

pub trait DashCalls: PlanCalls + ForgetCalls + DestructionCalls + ProjCalls {
    /// Component list 1 of the active village: every combat component.
    fn village_combats(&mut self) -> R<Vec<Ptr>>;
    fn dash_forget(&mut self, combat: Ptr, obj: Ptr) -> R<()>;
    fn status_clear(&mut self, obj: Ptr) -> R<()>;
}

/// The cap of one axis: the length at which `v` reaches the map edge ± MARGIN along it.
fn edge_cap(len: i32, v: i32, p: i32, size: i32) -> Option<i32> {
    let lim = match v {
        0 => return None,
        v if v > 0 => size.wrapping_sub(p).wrapping_add(MARGIN),
        _ => MARGIN.wrapping_neg().wrapping_sub(p),
    };
    Some(len.wrapping_mul(lim) / v)
}

/// The dash from `p` along `v`: setLength to MovementOverrideDistance `tiles` · 512, cut at the map edge ± MARGIN.
pub fn dash_vector(p: (i32, i32), v: (i32, i32), tiles: i32, map: (i32, i32)) -> (i32, i32) {
    let len = length(v);
    let mut cap = tiles.wrapping_mul(0x200);
    if len > 0 {
        for q in [edge_cap(len, v.0, p.0, map.0), edge_cap(len, v.1, p.1, map.1)].into_iter().flatten() {
            cap = cap.min(q);
        }
    }
    set_length(v, cap)
}

pub fn dash(c: &mut impl DashCalls, ab: Ptr) -> R<()> {
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let p = (vt::x(c, owner)?, vt::y(c, owner)?);
    let facing = |c: &mut _| -> R<(i32, i32)> { Ok(rotate((0x200, 0), character_heading(c, owner)?)) };
    let mut v = match c.i32(d, 0x254, "ability data+0x254 MovementOverrideTarget")? {
        3 => facing(c)?,
        2 => (CENTRE.wrapping_sub(p.0), CENTRE.wrapping_sub(p.1)),
        1 => return missing("unsupported dash toward the Town Hall (village list +0x1a8)"),
        _ => (0, 0),
    };
    if v == (0, 0) {
        v = facing(c)?;
    }
    let level = c.ptr(owner, 8, "obj+0x8 level")?;
    let map = (c.i32(level, 0x18, "level+0x18 width")?, c.i32(level, 0x1c, "level+0x1c height")?);
    let tiles = c.i32(d, 0x250, "ability data+0x250 MovementOverrideDistance")?;
    let v = dash_vector(p, v, tiles, map);
    if c.ptr(owner, 0x108, "char+0x108 status list")? != 0 {
        c.status_clear(owner)?;
    }
    let mov = movement_getter(c, owner)?;
    // Already dashing, so only the push is dropped.
    if !dashing(c, owner)? {
        return missing("dash push reset of a character not dashing");
    }
    c.write(mov + 0x128, 8, 0, "mov+0x128 push")?;
    c.set_i32(mov, 0x5c, 0, "mov+0x5c leap remaining")?;
    c.write(mov + 0x64, 2, 0, "mov+0x64")?;
    c.write(mov + 0x69, 1, 0, "mov+0x69")?;
    c.set_i32(mov, 0x6c, atan2deg(v), "mov+0x6c heading")?;
    let combat = combat_getter(c, owner)?;
    override_start(c, combat, v.0.wrapping_add(p.0), v.1.wrapping_add(p.1))?;
    leap_end_wind_reset(c, combat)?;
    c.write(combat + 0xa0, 8, 0, "combat+0xa0")?;
    for other in c.village_combats()? {
        if c.ptr(other, 0x498, "combat+0x498 master")? != owner && c.ptr(other, 0x28, "combat+0x28 target")? == owner {
            c.dash_forget(other, owner)?;
        }
    }
    for pr in c.village_projectiles()? {
        if c.ptr(pr, 0x168, "projectile+0x168 unit")? == owner {
            projectile_removed(c, pr, owner)?;
        }
    }
    for pet in c.pets(owner)? {
        let data = c.ptr(pet, 0x18, "char+0x18 data")?;
        if vt::data_type(c, data)? == PET && hp_0_test(c, pet)? && c.i32(pet, 0x144, "char+0x144 deploy delay")? == 0
            && (c.u8(pet, 0x194, "char+0x194")? == 0 || c.u8(pet, 0x195, "char+0x195")? != 0)
        {
            hold(c, pet, true)?;
        }
    }
    Ok(())
}
