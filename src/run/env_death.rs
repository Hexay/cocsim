//! The death calls of the run env (env_hit.rs `death`): the ability, destruction and open-spot callbacks, a
//! death part's rollback and the recount.
use super::env::BattleEnv;
use crate::destruction::{DestructionCalls, Tail, recount, star_flags};
use crate::mem::{Ptr, R};

impl crate::ability_on_death::DeathCalls for BattleEnv<'_> {
    fn village_characters(&mut self, ch: Ptr) -> R<Vec<Ptr>> {
        crate::home_walk::HomeCalls::side_characters(self, ch)
    }
    fn village_spells(&mut self) -> R<Vec<Ptr>> {
        crate::tick_calls::TickCalls::spells(self)
    }
    fn spell_word(&mut self, s: Ptr, off: u64, level: i32, what: &str) -> R<i32> {
        crate::tick_calls::TickCalls::spell_level_word(self, s, off, level, what)
    }
}

impl DestructionCalls for BattleEnv<'_> {
    fn village_buildings(&mut self) -> R<Vec<Ptr>> {
        crate::path_plan::PlanCalls::side_buildings(self, 0)
    }
    fn village_projectiles(&mut self) -> R<Vec<Ptr>> {
        Ok(self.m.img.objs.pool(1).to_vec())
    }
}

impl crate::character_death::OpenSpot for BattleEnv<'_> {
    fn open_spot(&mut self, x: i32, y: i32, r: i32) -> R<Option<(i32, i32)>> {
        crate::trap_tick::snap_passable(self, x, y, r)
    }
}

impl BattleEnv<'_> {
    /// A death part whose stop rolls back that part alone, as the death stands.
    pub(super) fn part(&mut self, tag: &'static str, f: impl FnOnce(&mut Self) -> R<()>) {
        if let Err(m) = self.attempt(f) {
            self.fallbacks.push(format!("{tag} skipped ({})", m.0.replace(": ", " - ")));
        }
    }

    /// Recounts destruction after a death. A battle still undecided is settled at the end of the sub-step, whereas the
    /// game decides it inside the step.
    pub(super) fn recount(&mut self, level: Ptr) {
        match self.attempt(|e| recount(e, level)) {
            Ok(Tail::Running) => {}
            Ok(Tail::Undecided) => self.fallbacks.push("battle-end tail <- the sub-step's end".into()),
            Err(m) => self.fallbacks.push(format!("battle-end recount skipped ({})", m.0.replace(": ", " - "))),
        }
        if let Err(m) = self.attempt(|e| star_flags(e, level)) {
            self.fallbacks.push(format!("battle-end star flags skipped ({})", m.0.replace(": ", " - ")));
        }
    }
}
