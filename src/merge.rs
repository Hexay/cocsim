//! Merging troops: two pieces of a split unit, such as Meteormites, find each other, walk together and combine into the
//! larger unit.
use super::ability_inherit::inherits_from;
use super::char_ctor::cdata;
use super::check_spawning::{Args, Kid, check_spawning};
use super::dead_removal::character_spent;
use super::gather::{GatherCalls, char_filter};
use super::gather_insert::{LIST_B, list_insert};
use super::mem::{Mem, Ptr, R, missing};
use super::mover::MoveCalls;
use super::object::{combat_getter, hitpoint_getter, hp_0_test, movement_getter};
use super::range::{d2_key, in_range};
use super::split::Inherit;
use super::step::re_evaluate;
use super::target_tests::{disabled, layer_test};
use super::vt::dist2;
use std::collections::HashMap;

/// The GlobalID of `MergeToCharacter`, next to the merge search radius.
const MERGE_GID: u64 = 0x814;
const MERGE_RADIUS: u64 = 0x430;
/// CharacterData +0x1a4 DeathShowTimeMS
const DEATH_SHOW: u64 = 0x1a4;

/// Both must be live units of the same data and team, neither timed nor about to be removed. `frozen` tests whether `t`
/// is frozen.
pub fn partner<C: Mem>(c: &mut C, combat: Ptr, t: Ptr, frozen: impl FnOnce(&mut C, Ptr) -> R<bool>) -> R<bool> {
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if !re_evaluate(c, data)? || t == 0 {
        return Ok(false);
    }
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let hp = hitpoint_getter(c, t)?;
    if hp == 0 || !hp_0_test(c, t)? || c.ptr(t, 0x18, "obj+0x18 data")? != c.ptr(owner, 0x18, "obj+0x18 data")? {
        return Ok(false);
    }
    let own = hitpoint_getter(c, owner)?;
    if c.i32(hp, 0x14, "hp+0x14 team")? != c.i32(own, 0x14, "hp+0x14 team")? || frozen(c, t)? {
        return Ok(false);
    }
    if c.get_type(owner)? != 1 || c.get_type(t)? != 1 || c.u8(owner, 0x18f, "char+0x18f lifetime")? != 0
        || c.u8(t, 0x18f, "char+0x18f lifetime")? != 0 {
        return Ok(false);
    }
    Ok(!character_spent(c, owner)? && !character_spent(c, t)?)
}

/// Returns the foe the partner is attacking instead of the partner when that foe is within the partner's range or
/// nearer to it than to the owner.
pub fn partner_or_foe(c: &mut impl GatherCalls, combat: Ptr, t: Ptr) -> R<Ptr> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let tc = combat_getter(c, t)?;
    let foe = c.ptr(tc, 0x28, "combat+0x28 target")?;
    if foe == 0 {
        return Ok(t);
    }
    let (fh, own) = (hitpoint_getter(c, foe)?, hitpoint_getter(c, owner)?);
    if fh != 0 && c.i32(fh, 0x14, "hp+0x14 team")? == c.i32(own, 0x14, "hp+0x14 team")? {
        return Ok(t);
    }
    let nearer = in_range(c, tc, foe, 100)? || dist2(c, t, foe)? < dist2(c, owner, t)?;
    Ok(if nearer { foe } else { t })
}

/// Partners are listed ahead of foes, in the side's list order.
pub fn merge_pass<C: GatherCalls>(c: &mut C, combat: Ptr, side: &[Ptr],
                                  mut duel: impl FnMut(&mut C, Ptr) -> R<bool>) -> R<()> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
    for &t in side {
        if t == owner || c.ptr(t, 0x18, "obj+0x18 data")? != data || !hp_0_test(c, t)? || disabled(c, t)?
            || !layer_test(c, combat, t)? || !duel(c, t)? || partner_or_foe(c, combat, t)? != t {
            continue;
        }
        if c.i32(t, 0x144, "char+0x144")? >= 1 || c.i32(t, 0x148, "char+0x148")? >= 1 {
            continue;
        }
        let tc = combat_getter(c, t)?;
        if c.i32(tc, 0x278, "combat+0x278")? >= 1 || c.ptr(tc, 0x4a0, "combat+0x4a0")? != 0 || !char_filter(c, combat, t)? {
            continue;
        }
        let mov = movement_getter(c, t)?;
        if c.u8(mov, 0x19c, "mov+0x19c")? != 0 && !in_range(c, combat, t, 100)? {
            continue;
        }
        let key = d2_key(c, combat, t)?;
        let r = cdata(c, data, MERGE_RADIUS, "CharacterData+0x430 MergeSearchRadius")? as i32;
        if key <= r.wrapping_mul(r) {
            list_insert(c, combat + LIST_B, t, key)?;
        }
    }
    Ok(())
}

/// The merged unit appears at the midpoint with the mean level, the abilities of both, a second of full damage
/// reduction and its max HP scaled by the parents' average HP percent. Both parents are removed on the next step.
pub fn merge(c: &mut impl MoveCalls, combat: Ptr, t: Ptr, datas: &HashMap<u32, Ptr>) -> R<Vec<Kid>> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(owner, 0x18, "obj+0x18 data")?;
    let gid = cdata(c, data, MERGE_GID, "CharacterData MergeToCharacter gid")? as u32;
    let Some(&kd) = datas.get(&gid) else { return missing(format!("MergeToCharacter CharacterData {gid} (no head)")) };
    let pct = percent(c, t)?.wrapping_add(percent(c, owner)?);
    let hp = hitpoint_getter(c, owner)?;
    let mean = |a: i32, b: i32| a.wrapping_add(b) / 2;
    let a = Args {
        troop: Some((kd, gid)),
        count: 1,
        level: mean(c.i32(t, 0x140, "char+0x140 level")?, c.i32(owner, 0x140, "char+0x140 level")?),
        x: mean(c.i32(t, 0x20, "obj+0x20 x")?, c.i32(owner, 0x20, "obj+0x20 x")?),
        y: mean(c.i32(t, 0x24, "obj+0x24 y")?, c.i32(owner, 0x24, "obj+0x24 y")?),
        pattern: 0,
        r: -1,
        team: c.i32(hp, 0x14, "hp+0x14 team")?,
        given: None,
        avatar: false,
    };
    let mut kids = check_spawning(c, owner, &a, None, None)?;
    let from = inherits_from(c, t, kd)?;
    for k in &mut kids {
        k.inherit = Some(Inherit { pct, div: 20000, shield: 1000, lifetime: false, life: 0 });
        k.abilities_from[1] = from;
    }
    let show = cdata(c, data, DEATH_SHOW, "CharacterData +0x1a4 DeathShowTimeMS")? as i32;
    for o in [owner, t] {
        c.set_i32(o, 0x130, show.wrapping_add(1), "no char+0x130 dead clock word")?;
    }
    Ok(kids)
}

fn percent(c: &mut impl Mem, ch: Ptr) -> R<i32> {
    let hp = hitpoint_getter(c, ch)?;
    let max = c.i32(hp, 0x1c, "hp+0x1c max hp")?;
    let now = c.i32(hp, 0x20, "hp+0x20 hp")?;
    Ok(if max != 0 { now.wrapping_mul(100) / max } else { 0 })
}
