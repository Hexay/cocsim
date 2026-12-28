//! Sorts a target candidate into a preference list according to what the attacker prefers.
use super::ability::immunity_check;
use super::gather_insert::{LIST_A, LIST_B, LIST_C};
use super::mem::{Mem, Ptr, R};
use super::object::{combat_getter, modifier_lookup};
use super::target_tests::{is_hero, is_wall, prefer_heroes_override, preferred_target};
use super::vt::data_type;

pub trait BucketCalls: Mem + Sized {
    /// Whether the candidate has exactly this data.
    fn same_data(&mut self, cdata: Ptr, pt: Ptr) -> R<bool> {
        Ok(cdata == pt)
    }
    /// BuildingData `cdata` class word `off` (+0x370 BuildingClass, +0x380 SecondaryTargetingClass, +0x388
    /// ActivatedClass) is set and is `cls` or a child of it.
    fn data_class_is(&mut self, cdata: Ptr, off: u64, cls: Ptr) -> R<bool> {
        let c = self.ptr(cdata, off, "BuildingData class word")?;
        Ok(c != 0 && class_is(self, c, cls)?)
    }
}

/// True if the class or one of its parent classes is `wanted`.
pub fn class_is(m: &mut impl Mem, mut c: Ptr, wanted: Ptr) -> R<bool> {
    loop {
        if c == wanted {
            return Ok(true);
        }
        let p = m.ptr(c, 0x80, "class+0x80 parent")?;
        if p == 0 {
            return Ok(false);
        }
        c = p;
    }
}

/// PreferHeroes (data +0x249) or its ability override (property 0x6d).
pub fn prefers_heroes_now(m: &mut impl Mem, combat: Ptr) -> R<bool> {
    let owner = m.ptr(combat, 8, "combat+0x8 owner")?;
    let mods = modifier_lookup(m, owner)?;
    if mods != 0 && immunity_check(m, mods, 0x6d)? {
        return prefer_heroes_override(m, mods);
    }
    let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(m.u8(data, 0x249, "data+0x249 PreferHeroes")? != 0)
}

/// PreferMasterTarget (data +0x24a) or combat +0x4a8.
pub fn prefer_master(m: &mut impl Mem, combat: Ptr) -> R<bool> {
    let data = m.ptr(combat, 0x18, "combat+0x18 data")?;
    Ok(m.u8(data, 0x24a, "data+0x24a PreferMasterTarget")? | m.u8(combat, 0x4a8, "combat+0x4a8")? != 0)
}

/// The master's current target (+0x498 → combat +0x28) is `cand`.
fn master_target_is(m: &mut impl Mem, combat: Ptr, cand: Ptr) -> R<bool> {
    let master = m.ptr(combat, 0x498, "combat+0x498 master")?;
    if master == 0 {
        return Ok(false);
    }
    let mc = combat_getter(m, master)?;
    Ok(m.ptr(mc, 0x28, "master combat+0x28 target")? == cand)
}

pub fn totem(m: &mut impl Mem, cand: Ptr) -> R<bool> {
    if m.get_type(cand)? != 1 {
        return Ok(false);
    }
    let cdata = m.ptr(cand, 0x18, "obj+0x18 data")?;
    if m.def_word(cdata, 0x233, "CharacterData+0x233 IsTotem")? == 0 {
        return Ok(false);
    }
    Ok(m.global_u8(0x774)? != 0)
}

pub fn prefer_helper(c: &mut impl BucketCalls, pt: Ptr, cand: Ptr) -> R<bool> {
    if pt == 0 || cand == 0 {
        return Ok(false);
    }
    let cdata = c.ptr(cand, 0x18, "obj+0x18 data")?;
    if c.same_data(cdata, pt)? || totem(c, cand)? {
        return Ok(true);
    }
    if data_type(c, pt)? == 6 && c.get_type(cand)? == 0 {
        if c.u8(pt, 0x7a, "PreferredTarget class+0x7a any building")? != 0 && !is_wall(c, cand)? {
            return Ok(true);
        }
        if c.data_class_is(cdata, 0x370, pt)? || c.data_class_is(cdata, 0x380, pt)? {
            return Ok(true);
        }
        // ActivatedClass counts once the candidate's combat +0x27e (woken) is set
        if !c.data_class_is(cdata, 0x388, pt)? {
            return Ok(false);
        }
        let cc = combat_getter(c, cand)?;
        return Ok(cc != 0 && c.u8(cc, 0x27e, "candidate combat+0x27e woken")? != 0);
    }
    // the client reads both data types first; pure reads, so the character test goes first (EngineMem serves no
    // BuildingData +0x18)
    if c.get_type(cand)? != 1 || data_type(c, pt)? != data_type(c, cdata)? {
        return Ok(false);
    }
    if c.def_word(cdata, 0x125, "CharacterData+0x125")? == 0 {
        return Ok(false);
    }
    Ok(c.ptr(cand, 0x168, "obj+0x168")? == pt)
}

pub fn prefers(c: &mut impl BucketCalls, combat: Ptr, cand: Ptr) -> R<bool> {
    let pt = preferred_target(c, combat)?;
    if prefer_helper(c, pt, cand)? {
        return Ok(true);
    }
    if prefers_heroes_now(c, combat)? {
        if is_hero(c, cand)? {
            return Ok(true);
        }
        let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
        if c.get_type(cand)? == 1 && (master != 0 || totem(c, cand)?) {
            return Ok(true);
        }
    }
    if !prefer_master(c, combat)? {
        return Ok(false);
    }
    master_target_is(c, combat, cand)
}

pub fn bucket(c: &mut impl BucketCalls, combat: Ptr, cand: Ptr) -> R<u64> {
    if prefer_master(c, combat)? {
        let a = if prefers_heroes_now(c, combat)? {
            if c.ptr(combat, 0x498, "combat+0x498 master")? == 0 {
                return Ok(LIST_C);
            }
            is_hero(c, cand)? || c.get_type(cand)? == 1
        } else {
            // Without a preferred target the generic path applies.
            if preferred_target(c, combat)? == 0 {
                return generic(c, combat, cand);
            }
            prefers(c, combat, cand)?
        };
        if a {
            return Ok(LIST_A);
        }
        return Ok(if master_target_is(c, combat, cand)? { LIST_B } else { LIST_C });
    }
    generic(c, combat, cand)
}

/// An exact building preference goes to list A, a class preference or any other match to list B.
fn generic(c: &mut impl BucketCalls, combat: Ptr, cand: Ptr) -> R<u64> {
    let pt = preferred_target(c, combat)?;
    let b = if pt == 0 || data_type(c, pt)? != 0 {
        prefers(c, combat, cand)?
    } else {
        if prefers(c, combat, cand)? {
            return Ok(LIST_A);
        }
        let cls = c.ptr(pt, 0x370, "PreferredTarget+0x370 BuildingClass")?;
        prefer_helper(c, cls, cand)?
    };
    Ok(if b { LIST_B } else { LIST_C })
}
