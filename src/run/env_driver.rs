//! The requests that combat and hero code make of the simulation driver.
use super::env::BattleEnv;
use crate::ability_grant::Grant;
use crate::ability_projectile::AbilityCalls;
use crate::building_death::{WEAPON_CENTRE_ATTACK, centre_attack};
use crate::hero_save::DriverCalls;
use crate::mem::{Mem, Ptr, R};
use crate::memory::data_ctx;
use crate::phoenix_save::{hatch, save};

impl DriverCalls for BattleEnv<'_> {
    fn evolve(&mut self, ch: Ptr) -> R<()> {
        if !self.hatch_births {
            return crate::mem::missing("evolve (births not collected)");
        }
        self.evolves.push(ch);
        Ok(())
    }
    fn give_ability(&mut self, ch: Ptr, gid: u32, lvl: i32, replace: bool) -> R<()> {
        self.grant_ability(Grant { to: ch, gid, lvl, source: 0, by_spell: true, replace })
    }
    fn phoenix_save(&mut self, ch: Ptr, egg: Ptr) -> R<()> {
        self.attempt(|e| save(e, ch, egg))
    }
    fn phoenix_hatch(&mut self, combat: Ptr) -> R<()> {
        self.late_birth("Phoenix hatch", |e| hatch(e, combat))
    }
    fn attack_on_death(&mut self, combat: Ptr) -> R<()> {
        let row = self.ptr(combat, 0x18, "combat+0x18 data")?;
        if self.m.data_pseudo(row, WEAPON_CENTRE_ATTACK, "WeaponData+0xa1 AttackCenterOnDeath")? == 0 {
            return Ok(());
        }
        self.late_birth("weapon attack on death", |e| {
            let was = std::mem::replace(&mut e.m.data, data_ctx(e.m.img, combat));
            let r = centre_attack(e, combat);
            e.m.data = was;
            r
        })
    }
}

impl BattleEnv<'_> {
    /// `f` in the late 3c, where only its own projectile is born.
    fn late_birth(&mut self, tag: &'static str, f: impl FnOnce(&mut Self) -> R<()>) -> R<()> {
        let was = self.births;
        self.births |= self.hatch_births;
        if !self.births {
            self.fallbacks.push(format!("{tag} projectile not born (births not collected)"));
        }
        let r = self.attempt(f);
        self.births = was;
        r
    }
}
