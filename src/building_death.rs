//! A destroyed building's delayed death blast: Bomb Tower damage and the Town Hall weapon's death spell. Some gear
//! overrides are unhandled and stop.
use super::ability::immunity_check;
use super::area_hit::{Area, area_hit};
use super::damage2::attack_layer;
use super::fire::fire;
use super::hit_spell::{After, HitCast};
use super::mem::{Ptr, R, missing};
use super::object::{combat_getter, hitpoint_getter, modifier_lookup};
use super::projectile_land::ProjCalls;
use super::range::level_index;
use super::step::{COOL, TARGET};
use super::vt::{x, y};

/// Death damage columns derived per building level.
const DIE_DAMAGE: u64 = 0x10a00;
const WEAPON_DELAY: u64 = 0x10a04;
const WEAPON_RADIUS: u64 = 0x10a08;
const WEAPON_SPELL: u64 = 0x10a0c;
const WEAPON_DAMAGE: u64 = 0x10a14;
/// +0xa1 AttackCenterOnDeath of the combat's data row: a Town Hall's by building level, a Spell Tower's by its mode
pub const WEAPON_CENTRE_ATTACK: u64 = 0x10a10;

fn weapon(c: &mut impl ProjCalls, b: Ptr) -> R<Ptr> {
    let comp = c.ptr(b, 0xc0, "obj+0xc0 component")?;
    if comp == 0 || c.u8(b, 0x36, "obj+0x36 component bits")? >> 1 & 1 == 0 {
        return Ok(0);
    }
    Ok(comp)
}

/// On the first dead tick a weapon that is off cooldown attacks its own building (Spell Towers cast on death).
pub fn centre_attack(c: &mut impl ProjCalls, combat: Ptr) -> R<()> {
    if c.i32(combat, COOL, "combat+0x140 cooldown")? >= 1 {
        return Ok(());
    }
    let b = c.ptr(combat, 8, "combat+0x8 owner")?;
    c.write(combat + TARGET, 8, b, "combat+0x28 target")?;
    fire(c, combat, 0, false, false)
}

/// `old`: the dead clock +0x1a0 before this tick's +64.
pub fn death_blast(c: &mut impl ProjCalls, b: Ptr, old: i32) -> R<()> {
    let hp = hitpoint_getter(c, b)?;
    if hp == 0 {
        return Ok(());
    }
    let data = c.ptr(b, 0x18, "obj+0x18 data")?;
    let level = c.i32(b, 0x158, "bld+0x158 level")?;
    let armed = weapon(c, b)? != 0;
    if c.ptr(b, 0x140, "bld+0x140 upgrade")? != 0 || c.i32(b, 0x1ac, "bld+0x1ac")? > 0 {
        return Ok(());
    }
    let combat = combat_getter(c, b)?;
    if old == 0 && combat != 0 {
        c.attack_on_death(combat)?;
    }
    let delay = if armed {
        c.level_word(data, WEAPON_DELAY, level, "WeaponData+0x38 DieDamageDelay")? as i32
    } else {
        c.def_word(data, 0x10c, "BuildingData+0x10c DieDamageDelay")? as i32
    };
    if old > delay || delay >= old.wrapping_add(64) {
        return Ok(());
    }
    let mods = modifier_lookup(c, b)?;
    if mods != 0 {
        // Gear overrides of delay, damage, radius and team.
        for p in [0x52, 0x21, 0x50, 0x63] {
            if immunity_check(c, mods, p)? {
                return missing(format!("unsupported death blast ability property={p:#x}"));
            }
        }
    }
    let damage = if armed {
        c.level_word(data, WEAPON_DAMAGE, level, "WeaponData+0x30 DieDamage")?
    } else {
        c.level_word(data, DIE_DAMAGE, level, "BuildingData+0x100 DieDamage")?
    };
    let damage = (damage as i32).wrapping_mul(100);
    let radius = if armed {
        c.level_word(data, WEAPON_RADIUS, level, "WeaponData+0x34 DieDamageRadius")? as i32
    } else {
        c.def_word(data, 0x108, "BuildingData+0x108 DieDamageRadius")? as i32
    };
    if damage < 1 || radius < 1 {
        return Ok(());
    }
    let combat = combat_getter(c, b)?;
    let layer = if combat == 0 {
        2
    } else {
        let lvl = c.ptr(b, 8, "obj+0x8 level")?;
        let mode = level_index(c, lvl)?;
        attack_layer(c, combat, mode)?
    };
    let team = c.i32(hp, 0x14, "hp+0x14 team")?;
    let (cx, cy) = (x(c, b)?, y(c, b)?);
    let a = Area {
        src_gid: 0, x: cx, y: cy, radius, damage, class: 0, class_pct: 0, team, layer, mask: 0, push: 0, push_time: 0,
        push_limit: 0, hero_pct: 100, src: b, wall_pct: 100, slow: 0, cone: 0, aim: 0, reflect: true,
        hide_vfx: false,
    };
    area_hit(c, &a)?;
    if !armed {
        return Ok(());
    }
    let gid = c.level_word(data, WEAPON_SPELL, level, "WeaponData+0x78 DieDamageSpell")? as u32;
    if gid == 0 {
        return Ok(());
    }
    let spell = c.spell_data(gid);
    let lvl_ptr = c.ptr(b, 8, "obj+0x8 level")?;
    let (w28, w2c) = (c.i32(b, 0x28, "obj+0x28")?, c.i32(b, 0x2c, "obj+0x2c")?);
    c.cast_hit_spell(HitCast {
        data: spell, level: lvl_ptr, lvl: 0, w28, w2c, x: cx, y: cy, words: vec![(0x150, 4, team as u32 as u64)],
        after: After::Nothing,
    })
}
