//! Spells that shield, make immortal or grant no-clipping to the units they cover.
use super::area_hit::targetable;
use super::hit::{HP, REVIVED};
use super::char_state::no_clip;
use super::mem::{Ptr, R};
use super::object::{hitpoint_getter, movement_getter};
use super::vt::flies;
use super::projectile_land::ProjCalls;
use super::spell_status::{prop_5f, spell_objects};
use super::spell_tick::{lv, scalar};
use super::target_class::target_class;

const SHIELD: i32 = 0;
const IMMORTAL: i32 = 1;
const NO_CLIP: i32 = 3;

pub fn shields(c: &mut impl ProjCalls, s: Ptr, ox: i32, oy: i32) -> R<()> {
    let shield = lv(c, s, 0x2f0, "SpellData+0x2f0 ShieldTime")?;
    let immortal = lv(c, s, 0x2e8, "SpellData+0x2e8 ImmortalTime")?;
    let no_clip = scalar(c, s, 0x498, "SpellData+0x498 NoClipping")? != 0;
    if shield == 0 && immortal == 0 && !no_clip {
        return Ok(());
    }
    let mut team = c.i32(s, 0x150, "spell+0x150 team")?;
    if scalar(c, s, 0x408, "SpellData+0x408")? != 0 {
        team = 1 - team;
    }
    if shield != 0 {
        apply(c, s, ox, oy, shield, team, SHIELD)?;
    }
    if immortal != 0 {
        apply(c, s, ox, oy, immortal, team, IMMORTAL)?;
    }
    if no_clip {
        let ms = lv(c, s, 0x140, "SpellData+0x140 BoostTimeMS")?;
        apply(c, s, ox, oy, ms, team, NO_CLIP)?;
    }
    Ok(())
}

/// Applies the effect to each living object of `team` within range.
fn apply(c: &mut impl ProjCalls, s: Ptr, ox: i32, oy: i32, ms: i32, team: i32, mode: i32) -> R<()> {
    let mask = scalar(c, s, 0x40c, "SpellData+0x40c immunity mask")? as u32;
    let own = c.i32(s, 0x150, "spell+0x150 team")? == team;
    for obj in spell_objects(c, s, ox, oy, team == 0)? {
        let hp = hitpoint_getter(c, obj)?;
        if hp == 0 || target_class(c, obj)? & mask != 0 || !targetable(c, obj)? {
            continue;
        }
        if c.i32(hp, 0x14, "hp+0x14 team")? != team || c.hp_i32(hp, HP, "hp+0x20 hp")? < 1 {
            continue;
        }
        if own && prop_5f(c, obj)? {
            continue;
        }
        match mode {
            SHIELD => {
                let pct = lv(c, s, 0x2f8, "SpellData+0x2f8 ShieldPercent")?;
                c.shield_add(hp, pct, ms / 64)?;
                c.set_i32(hp, 0x118, 0, "hp+0x118 heal block")?;
            }
            IMMORTAL => {
                if c.hp_read(hp, REVIVED, 1, "hp+0x31 revived")? == 0 {
                    c.set_i32(hp, 0x98, ms, "hp+0x98 extra life")?;
                }
                c.set_i32(hp, 0x118, 0, "hp+0x118 heal block")?;
            }
            // a walking character with movement and mov +0x19c clear
            _ => {
                if c.get_type(obj)? == 1 && !flies(c, obj)? {
                    let mov = movement_getter(c, obj)?;
                    if mov != 0 && c.u8(mov, 0x19c, "mov+0x19c")? == 0 {
                        no_clip(c, obj, ms / 64)?;
                    }
                }
            }
        }
    }
    Ok(())
}
