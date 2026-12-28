//! The Phoenix save: a lethal hit on a hero is stopped when one of its pets can resurrect it.
use super::char_ctor::clevel;
use super::hit::HitCalls;
use super::mem::{Mem, Ptr, R, missing};
use super::object::hp_0_test;
use super::memory::Memory;

/// Births and allocations that a pass cannot make itself. The defaults stop with an error.
pub trait DriverCalls: Mem {
    fn phoenix_save(&mut self, ch: Ptr, egg: Ptr) -> R<()> {
        let _ = (ch, egg);
        missing("unsupported Phoenix save (Egg found)")
    }
    fn phoenix_hatch(&mut self, combat: Ptr) -> R<()> {
        let _ = combat;
        missing("unsupported Phoenix hatch")
    }
    fn attack_on_death(&mut self, combat: Ptr) -> R<()> {
        let _ = combat;
        missing("weapon attack on death is not driven here")
    }
    /// Evolves `ch` from its object tick.
    fn evolve(&mut self, ch: Ptr) -> R<()> {
        let _ = ch;
        missing("evolve is not driven here")
    }
    /// Gives `ch` a new ability. `replace` first removes an inactive one of the same kind.
    fn give_ability(&mut self, ch: Ptr, gid: u32, lvl: i32, replace: bool) -> R<()> {
        let _ = (ch, gid, lvl, replace);
        missing("GiveSpecialAbility: ability allocation is not driven here")
    }
}

impl DriverCalls for Memory<'_> {}

/// The first living pet of the hero that can resurrect it.
pub fn find_egg(m: &mut impl HitCalls, ch: Ptr) -> R<Ptr> {
    let list = m.ptr(ch, 0x128, "char+0x128 pets")?;
    if list == 0 {
        return Ok(0);
    }
    let pets = match m.ptr_list(list, 0, 0xc, "char+0x128 pets") {
        Ok(l) => l,
        Err(_) => m.master_pets(ch)?,
    };
    for pet in pets {
        if m.get_type(pet)? != 1 || !hp_0_test(m, pet)? {
            continue;
        }
        let data = m.ptr(pet, 0x18, "pet+0x18 data")?;
        if m.def_word(data, 0x458, "CharacterData+0x458 HeroDeathAbilityType")? != 1 {
            continue;
        }
        let lvl = m.i32(pet, 0x140, "char+0x140 level")?;
        if clevel(m, data, 0x460, lvl, "CharacterData+0x460 HeroDeathAbilityLevel")? > 0
            && m.def_word(data, 0x470, "CharacterData+0x470 HeroDeathAbilitySpell")? != 0 {
            return Ok(pet);
        }
    }
    Ok(0)
}

/// Returns true when the save fires.
pub fn hero_lethal_save(m: &mut impl HitCalls, ch: Ptr) -> R<bool> {
    let egg = find_egg(m, ch)?;
    if egg == 0 {
        return Ok(false);
    }
    m.phoenix_save(ch, egg)?;
    Ok(true)
}
