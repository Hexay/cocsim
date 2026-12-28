//! Units and spells released by damage taken.
use super::char_ctor::clevel;
use super::hit::{DAMAGE_TAKEN, HitCalls};
use super::mem::{Ptr, R, missing};

pub const SPAWNED: u64 = 0x104;

/// Every set amount of damage spawns more children, up to the level's secondary troop count. Without a count, as for a
/// Yeti, nothing spawns.
pub fn spawn_on_damage(c: &mut impl HitCalls, hp: Ptr, ch: Ptr) -> R<()> {
    let def = c.ptr(ch, 0x18, "char+0x18 data")?;
    let per = c.def_word(def, 0x3a0, "CharacterData+0x3a0 spawn per damage")? as i32;
    let n = c.def_word(def, 0x3a4, "CharacterData+0x3a4 spawn count")? as i32;
    if per < 1 || n < 1 {
        return Ok(());
    }
    let spawned = c.hp_i32(hp, SPAWNED, "hp+0x104 spawned")?;
    let done = spawned / n;
    let due = c.hp_i32(hp, DAMAGE_TAKEN, "hp+0x100 damage taken")?.wrapping_sub(done.wrapping_mul(per));
    if per > due {
        return Ok(());
    }
    let level = c.i32(ch, 0x140, "char+0x140 level")?;
    if spawned.wrapping_add(n) > clevel(c, def, 0x170, level, "CharacterData+0x170 SecondaryTroopCnt")? as i32 {
        return Ok(());
    }
    let more = (due / per).wrapping_mul(n);
    c.release_damaged(ch, more)?;
    c.set_hp_i32(hp, SPAWNED, spawned.wrapping_add(more), "hp+0x104 spawned")
}

/// A building weapon casts `SpellOnDamage` after every `DamageToTriggerSpell` of damage, a limited number of times.
pub(crate) fn building_spawn(c: &mut impl HitCalls, hp: Ptr, owner: Ptr) -> R<()> {
    let comp = c.ptr(owner, 0xc0, "obj+0xc0 component")?;
    if comp == 0 || c.u8(owner, 0x36, "obj+0x36 component bits")? & 2 == 0 {
        return Ok(());
    }
    // No weapon sets `DamageToTriggerSpell`, so a missing value reads as 0.
    let Ok(data) = c.ptr(comp, 0x18, "comp+0x18 data") else { return Ok(()) };
    let lv = c.i32(comp, 0x20, "comp+0x20 level")? as u64;
    let rows = c.ptr(data, 0xb0, "data+0xb0 levels")?;
    let row = c.ptr(rows, 8 * lv, "level row")?;
    let every = c.i32(row, 0x98, "row+0x98 damage per spawn")?;
    let k = c.hp_i32(hp, 0x128, "hp+0x128 spawns")?;
    if every >= 1 && c.hp_i32(hp, DAMAGE_TAKEN, "hp+0x100")?.wrapping_sub(k.wrapping_mul(every)) >= every
        && k < c.i32(row, 0x9c, "row+0x9c max spawns")? {
        return missing("unsupported damage spawn");
    }
    Ok(())
}
