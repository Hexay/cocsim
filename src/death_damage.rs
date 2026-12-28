//! A character's death damage, dealt once after its delay. Skipped for suicide attackers that spent their attacks and
//! for expired timed characters.
use super::ability::immunity_check;
use super::area_hit::{Area, AreaCalls, area_hit};
use super::char_ctor::{cdata, clevel};
use super::hit::HitCalls;
use super::mem::{Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup};
use super::pierce_victim::lethal_hit;
use super::split::merges_back;

/// A unit with a limited attack count dies once it has used them all, as Firemites do.
pub fn attack_count_death(c: &mut impl HitCalls, ch: Ptr) -> R<()> {
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    let level = c.i32(ch, 0x140, "char+0x140 level")?;
    let count = clevel(c, data, 0x180, level, "CharacterData+0x180 AttackCount")? as i32;
    if count <= 0 {
        return Ok(());
    }
    let (hp, combat) = (hitpoint_getter(c, ch)?, combat_getter(c, ch)?);
    if hp == 0 || combat == 0 || count > c.i32(combat, 0x110, "combat+0x110 attacks")? {
        return Ok(());
    }
    let max = c.i32(hp, 0x1c, "hp+0x1c max hp")?;
    let pct = if max == 0 { 0 } else { c.i32(hp, 0x20, "hp+0x20 hp")?.wrapping_mul(100) / max };
    c.set_i32(ch, 0x224, pct, "char+0x224 HP % at spent attacks")?;
    // a Meteor Golem thrown apart: +0x1a7 (its owner +0x10 vt+0xb0 animation call is presentation)
    if c.def_word(data, 0x118, "CharacterData+0x118 SecondaryTroop")? != 0 && merges_back(c, data)? {
        c.write(ch + 0x1a7, 1, 1, "char+0x1a7 split")?;
    }
    lethal_hit(c, hp)
}

/// `old`: the dead clock +0x130 before this tick's +64.
pub fn death_damage(c: &mut impl AreaCalls, ch: Ptr, old: i32) -> R<()> {
    let data = c.ptr(ch, 0x18, "obj+0x18 data")?;
    let mods = modifier_lookup(c, ch)?;
    if mods != 0 {
        // Gear overrides for the delay, damage, radius and target team.
        for p in [0x52, 0x21, 0x50, 0x63] {
            if immunity_check(c, mods, p)? {
                return missing(format!("unsupported death damage ability property={p:#x}"));
            }
        }
    }
    let delay = cdata(c, data, 0x19c, "CharacterData+0x19c DieDamageDelay")? as i32;
    if old > delay || delay >= old.wrapping_add(64) {
        return Ok(());
    }
    let level = c.i32(ch, 0x140, "char+0x140 level")?;
    let combat = combat_getter(c, ch)?;
    if cdata(c, data, 0x1a8, "CharacterData+0x1a8 NoDieDamageForSuicide")? != 0 {
        let count = clevel(c, data, 0x180, level, "CharacterData+0x180 AttackCount")? as i32;
        if combat == 0 {
            return missing("death damage AttackCount of a character without combat");
        }
        if count <= c.i32(combat, 0x110, "combat+0x110 attacks")? {
            return Ok(());
        }
    }
    if c.u8(ch, 0x18f, "char+0x18f lifetime")? != 0 && c.i32(ch, 0x1d0, "char+0x1d0 lifetime")? < 0 {
        return Ok(());
    }
    let damage = (clevel(c, data, 0x190, level, "CharacterData+0x190 DieDamage")? as i32).wrapping_mul(1000) / 10;
    let radius = cdata(c, data, 0x198, "CharacterData+0x198 DieDamageRadius")? as i32;
    let hp = hitpoint_getter(c, ch)?;
    if damage < 1 || radius < 1 || hp == 0 {
        return Ok(());
    }
    if combat == 0 {
        return missing("death damage class pair of a character without combat");
    }
    // The preferred target class and its damage percentage, read from the combat component.
    let (class, pct) = (c.ptr(combat, 0x230, "combat+0x230 PreferredTarget")?, c.i32(combat, 0x238, "combat+0x238 percent")?);
    let (class, class_pct) = if class != 0 && pct >= 200 { (class, pct) } else { (0, 0) };
    let air = cdata(c, data, 0x1a0, "CharacterData+0x1a0 DieDamageAffectsAir")? != 0;
    let a = Area {
        src_gid: 0, x: c.i32(ch, 0x20, "obj+0x20 x")?, y: c.i32(ch, 0x24, "obj+0x24 y")?, radius, damage, class,
        class_pct, team: c.i32(hp, 0x14, "hp+0x14 team")?, layer: if air { 2 } else { 1 }, mask: 0, push: 0,
        push_time: 0, push_limit: 0, hero_pct: 100, src: ch, wall_pct: 100, slow: 0, cone: 0, aim: 0,
        reflect: true, hide_vfx: false,
    };
    area_hit(c, &a)
}
