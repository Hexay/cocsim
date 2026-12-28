//! Spell updates around deployment: spawning a chained spell and moving a targeted spell onto its target.
use super::hit_spell::{After, HitCast};
use super::mem::{Mem, Ptr, R};
use super::object::combat_getter;
use super::projectile_land::ProjCalls;
use super::spell_tick::{lv, scalar};
use super::vt::{x, y};

/// Casts the ChainSpell once, at this spell's position and for its team.
pub fn chain(c: &mut impl ProjCalls, s: Ptr) -> R<()> {
    if c.u8(s, 0x165, "spell+0x165 chain pending")? == 0 {
        return Ok(());
    }
    let gid = lv(c, s, 0x440, "SpellData+0x440 ChainSpell")?;
    if gid == 0 {
        return Ok(());
    }
    let data = c.spell_data(gid as u32);
    let lvl = lv(c, s, 0x450, "SpellData+0x450 ChainSpellLevel")?;
    let cast = chain_cast(c, s, data, lvl)?;
    c.cast_hit_spell(cast)?;
    c.write(s + 0x165, 1, 0, "spell+0x165 chain pending")
}

/// The chained spell's build words: at the spell, its +0x28 / +0x2c and team; ticked once in the creation sub-step.
pub fn chain_cast(c: &mut impl Mem, s: Ptr, data: Ptr, lvl: i32) -> R<HitCast> {
    Ok(HitCast {
        data,
        level: c.ptr(s, 8, "spell+0x8 level")?,
        lvl,
        w28: c.i32(s, 0x28, "spell+0x28")?,
        w2c: c.i32(s, 0x2c, "spell+0x2c")?,
        x: c.i32(s, 0x20, "spell+0x20 x")?,
        y: c.i32(s, 0x24, "spell+0x24 y")?,
        words: vec![(0x150, 4, c.i32(s, 0x150, "spell+0x150 team")? as u32 as u64)],
        after: After::Step,
    })
}

/// Moves the deploying spell onto its target. With TargetedAgainEffect the target also counts the hit.
pub fn sync(c: &mut impl ProjCalls, s: Ptr, target: Ptr) -> R<()> {
    let (tx, ty) = (x(c, target)?, y(c, target)?);
    c.set_i32(s, 0x20, tx, "spell+0x20 x")?;
    c.set_i32(s, 0x24, ty, "spell+0x24 y")?;
    if scalar(c, s, 0x218, "SpellData+0x218 TargetedAgainEffect")? == 0 {
        return Ok(());
    }
    let combat = combat_getter(c, target)?;
    let n = c.i32(combat, 0x494, "combat+0x494 targeted count")?;
    c.set_i32(combat, 0x494, n.wrapping_add(1), "combat+0x494 targeted count")
}
