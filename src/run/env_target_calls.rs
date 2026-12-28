//! What target selection asks for: finding a target, stepping, gathering candidates and the smart healer's choice.
use super::env::BattleEnv;
use super::env_calls::unsupported;
use crate::combat_tick::frozen;
use crate::find_target::{FindTargetCalls, find_target};
use crate::gather::{GatherCalls, char_filter, gather};
use crate::master_re_find::ReFindCalls;
use crate::mem::{Mem, Ptr, R};
use crate::gather_lists::{emulated_debris, team_members};
use crate::range;
use crate::smart_healer::{SmartHealerCalls, smart_healer};
use crate::step::{StepCalls, active, set_target};
use crate::target_class::target_class;
use crate::target_tests as tt;
use crate::valid::ValidCalls;
use crate::vt::data_type;

impl BattleEnv<'_> {
    /// The owner's team (`same`) or its enemies, counting kills and hero revivals from earlier in this pass.
    pub(super) fn live_team(&mut self, combat: Ptr, same: bool) -> R<Vec<Ptr>> {
        let mut v = Vec::new();
        for o in team_members(&mut self.m, combat, same)? {
            if crate::object::hp_0_test(self, o)? { v.push(o) }
        }
        Ok(v)
    }

    /// The candidate list is kept so removed objects can later be dropped from it.
    fn lay_candidates(&mut self, combat: Ptr, same: bool) -> R<Vec<Ptr>> {
        let data = self.ptr(combat, 0x18, "combat+0x18 data")?;
        let v = if !same && self.u8(data, 0x1a0, "data+0x1a0 ConsumeDebrisOnSummon")? != 0 {
            emulated_debris(&mut self.m, combat)?
        } else {
            self.live_team(combat, same)?
        };
        self.cand_lists.insert(combat, v.clone());
        Ok(v)
    }
}

impl FindTargetCalls for BattleEnv<'_> {
    fn ability_preferred_target(&mut self, m: Ptr) -> R<Ptr> { tt::ability_preferred_target(self, m) }
    fn fight_with_groups_pick(&mut self, combat: Ptr, slot: u32, old: Ptr) -> R<bool> {
        self.attempt(|e| crate::warden_pick::warden_pick(e, combat, slot, old))
    }
    fn movement_override_start(&mut self, c: Ptr, x: i32, y: i32) -> R<()> {
        crate::override_start::override_start(self, c, x, y).map(|_| ())
    }
    fn squad_target(&mut self, combat: Ptr, squad: i32) -> R<Ptr> { crate::squad_target::squad_target(self, combat, squad) }
    fn vcall_118(&mut self, o: Ptr) -> R<bool> { active(self, o) }
    fn layer_test(&mut self, c: Ptr, o: Ptr) -> R<bool> { tt::layer_test(self, c, o) }
    fn smart_healer(&mut self, combat: Ptr) -> R<Ptr> { self.attempt(|e| smart_healer(e, combat)) }
    /// The village's worker manager.
    fn worker_manager(&mut self, l: Ptr) -> R<Ptr> {
        let v = self.i32(l, 0x490, "level+0x490 village")?;
        self.ptr(l, 0x98 + 8 * v as u64, "level+0x98 worker manager")
    }
    /// A builder hut's current task. Only construction creates one and war bases have none, so there is never a task.
    fn builder_task(&mut self, _: Ptr, _: Ptr) -> R<Ptr> { Ok(0) }
    fn untargetable_test(&mut self, o: Ptr) -> R<bool> { tt::cloaked(self, o) }
    fn vcall_240(&mut self, _: Ptr, _: Ptr) -> R<()> { Ok(()) }
    fn preferred_target_pick(&mut self, _: Ptr) -> R<Ptr> { unsupported("PreferredTargetNoTargeting pick") }
    fn vcall_38(&mut self, d: Ptr) -> R<i32> { data_type(self, d) }
    fn wall_pick(&mut self, c: Ptr) -> R<Ptr> { self.attempt(|e| crate::wall_pick::wall_pick(e, c)) }
    fn gather_key(&mut self, c: Ptr, s: u32, o: Ptr, k: bool) -> R<Ptr> { self.attempt(|e| gather(e, c, s, o, k)) }
    fn choose(&mut self, l: Ptr, c: Ptr) -> R<Ptr> { self.attempt(|e| crate::choose::choose(e, l, c)) }
    fn d2_key(&mut self, c: Ptr, t: Ptr) -> R<i32> { range::d2_key(self, c, t) }
    fn duel_pick(&mut self, c: Ptr, t: Ptr) -> R<Ptr> { crate::merge::partner_or_foe(self, c, t) }
}

impl StepCalls for BattleEnv<'_> {
    fn find_target_call(&mut self, combat: Ptr, slot: u32, old: Ptr, flag: bool) -> R<()> {
        let ft = find_target(self, combat, slot, old, flag)?;
        set_target::apply(self, combat, slot, &ft)
    }
    fn gather_call(&mut self, combat: Ptr, slot: u32, old: Ptr, stick: bool) -> R<()> {
        self.attempt(|e| gather(e, combat, slot, old, stick)).map(|_| ())
    }
    fn frozen(&mut self, obj: Ptr) -> R<bool> { frozen(self, obj) }
    fn char_filter(&mut self, c: Ptr, o: Ptr) -> R<bool> { char_filter(self, c, o) }
    fn sees_cloaked(&mut self, m: Ptr) -> R<bool> { tt::sees_cloaked(self, m) }
    fn prefer_heroes_override(&mut self, m: Ptr) -> R<bool> { tt::prefer_heroes_override(self, m) }
    fn damage_radius_override(&mut self, m: Ptr) -> R<i32> { crate::ability::damage_radius_override(self, m) }
    fn cooldown_override(&mut self, m: Ptr) -> R<i32> { crate::ability::cooldown_override(self, m) }
    fn hero_candidate_bucket(&mut self, c: Ptr, g: Ptr) -> R<Ptr> { Ok(c + crate::bucket::bucket(self, c, g)?) }
    fn master_re_find(&mut self, combat: Ptr) -> R<Ptr> {
        self.attempt(|e| crate::master_re_find::master_re_find(e, combat))
    }
    fn fec728(&mut self, mov: Ptr) -> R<bool> { crate::mover::path_clear(self, mov) }
    /// Absent from DynamicFeatureFlags in data/content/19.32.15/globals.json: the lookup returns null.
    fn refresh_delay_flag(&mut self, _: Ptr) -> R<bool> { Ok(false) }
    fn forced_drop(&mut self, combat: Ptr) -> R<()> { crate::forced_drop::forced_drop(self, combat, -1, false, false) }
    fn target_groups(&mut self, c: Ptr, f: bool) -> R<()> { crate::target_groups::target_groups(self, c, f).map(|_| ()) }
    fn replan(&mut self, mov: Ptr) -> R<()> {
        if let Err(m) = self.attempt(|e| crate::replan::replan(e, mov)) {
            self.fallbacks.push(format!("re-plan skipped: {}", m.0));
        }
        Ok(())
    }
    fn home_walk(&mut self, mov: Ptr) -> R<()> { crate::home_walk::home_walk(self, mov) }
    /// Drops the unit's waypoints and plans a new path to the centre of its hut.
    fn builder_walk(&mut self, combat: Ptr, hut: Ptr) -> R<()> {
        let owner = self.ptr(combat, 8, "combat+0x8 owner")?;
        let mov = crate::object::movement_getter(self, owner)?;
        self.write(mov + 0x28, 8, 0, "mov+0x28 waypoint list")?;
        let goal = (crate::vt::x(self, hut)?, crate::vt::y(self, hut)?);
        crate::path_plan::pathfinder_flags(self, mov, goal, false).map(|_| ())
    }
    fn builder_home(&mut self, combat: Ptr) -> R<()> { super::env_hit::builder_home(self, combat) }
    /// Only buildings can carry the radius mark.
    fn radius_marks(&mut self, combat: Ptr) -> R<()> {
        let team = crate::path_plan::PlanCalls::side_buildings(self, combat)?;
        for hp in crate::radius_marks::marked(self, combat, &team)? {
            self.laid.push(super::env_move::Laid::Mark(hp, combat));
        }
        Ok(())
    }
    fn abilities_reset(&mut self, mods: Ptr) -> R<()> {
        if !self.births && !self.free_run {
            return self.copied("ability reset");
        }
        if let Err(m) = self.attempt(|e| crate::ability_reset::abilities_reset(e, mods)) {
            self.fallbacks.push(format!("ability reset skipped ({})", m.0.replace(": ", " - ")));
        }
        Ok(())
    }
}

impl GatherCalls for BattleEnv<'_> {
    /// A builder's (+0x4a0 home hut) filter +0x80 passes its own team, the others' the foes.
    fn candidates(&mut self, combat: Ptr) -> R<Vec<Ptr>> {
        let builder = self.ptr(combat, 0x4a0, "combat+0x4a0 builder hut")? != 0;
        self.lay_candidates(combat, builder)
    }
    fn damage_0(&mut self, combat: Ptr) -> R<i32> { ValidCalls::damage_0(self, combat) }
    fn known_wall(&mut self, o: Ptr) -> bool {
        let img = self.m.img;
        self.births && self.roster.get_or_insert_with(|| img.roster(&mut self.m)).as_ref().is_some_and(|r| r.walls.contains(&o))
    }
    fn immunity_class(&mut self, o: Ptr) -> R<u32> { target_class(self, o) }
    fn same_room(&mut self, c: Ptr, o: Ptr) -> R<bool> {
        self.attempt(|e| crate::goal_map::same_room(e, c, o))
    }
    /// `merge_pass` and its partner test consider only objects of the owner's data and team.
    fn merge_pass(&mut self, combat: Ptr) -> R<()> {
        let side = ReFindCalls::characters(self, combat)?;
        crate::merge::merge_pass(self, combat, &side, |e, t| ValidCalls::duel_able_foe_test(e, combat, t))
    }
    fn builder_pass(&mut self, combat: Ptr, _: Ptr) -> R<()> {
        let cands = self.cand_lists.get(&combat).cloned().unwrap_or_default();
        crate::builder_gather::builder_pass(self, combat, &cands)
    }
}

impl SmartHealerCalls for BattleEnv<'_> {
    fn healer_candidates(&mut self, combat: Ptr) -> R<Vec<Ptr>> { self.lay_candidates(combat, true) }
}

impl ReFindCalls for BattleEnv<'_> {
    fn characters(&mut self, pet: Ptr) -> R<Vec<Ptr>> { crate::home_walk::HomeCalls::side_characters(self, pet) }
    fn active(&mut self, o: Ptr) -> R<bool> { active(self, o) }
    fn master_died(&mut self, ab: Ptr) -> R<()> {
        self.attempt(|e| crate::master_re_find::master_died(e, ab))
    }
    fn level_boost(&mut self, obj: Ptr, b: &crate::boost_aura::Boost) -> R<()> {
        self.attempt(|e| crate::boost_aura::level_boost(e, obj, b))
    }
}
