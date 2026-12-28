//! Abilities that an activation gives to other characters or to the owner's master (Angry Jelly, Phase Fennec).
use super::ability_activate::prop;
use super::ability_projectile::AbilityCalls;
use super::mem::{Ptr, R, missing};
use super::object::combat_getter;

#[derive(Clone, Copy, Debug)]
pub struct Grant {
    pub to: Ptr,
    pub gid: u32,
    pub lvl: i32,
    pub source: Ptr,
    /// Set for a spell's grant, which replaces a held ability of the same data.
    pub by_spell: bool,
    pub replace: bool,
}

/// `alive` is whether the owner still has HP.
pub fn grants(c: &mut impl AbilityCalls, ab: Ptr, alive: bool) -> R<()> {
    if prop(c, ab, 0x22)? {
        return missing("unsupported GiveAbilityToCharacter");
    }
    if !alive || !prop(c, ab, 0x23)? {
        return Ok(());
    }
    let d = c.ptr(ab, 0x18, "ability+0x18 data")?;
    if c.u8(d, 0x24c, "ability data+0x24c")? == 0 {
        return Ok(());
    }
    let owner = c.ptr(ab, 0x38, "ability+0x38 owner")?;
    let combat = combat_getter(c, owner)?;
    let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
    if master == 0 {
        return Ok(());
    }
    let data = c.ptr(d, 0x240, "ability data+0x240 GivenAbility")?;
    let lvl = c.i32(d, 0x248, "ability data+0x248 GivenAbilityLevel")?;
    let source = if c.u8(d, 0x258, "ability data+0x258 GivenAbilityTargetsOwner")? & 1 != 0 { owner } else { 0 };
    let gid = c.i32(data, 0x18, "SpecialAbilityData+0x18 GlobalID")? as u32;
    c.grant_ability(Grant { to: master, gid, lvl, source, by_spell: false, replace: false })
}
