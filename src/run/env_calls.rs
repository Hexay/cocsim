//! Connects the combat update to what it calls on a unit's own combat, such as status lists, abilities, firing and area
//! damage. A call that cannot be answered stops the unit's tick.
use super::env::BattleEnv;
use super::env_slow::{SLOW_LIST, entries, ticked, with_queued};
use crate::ability_projectile::{AbilityCalls, ability_projectile};
use crate::bucket::BucketCalls;
use crate::combat_tick::TickCalls;
use crate::fire_aim::{Projectile, Projectiles};
use crate::gather_insert::InsertCalls;
use crate::mem::{Mem, Ptr, R, missing};
use crate::gather_lists::{emulated_blocked_tile, projectile_pulls};
use crate::range;
use crate::reach_flyer::ReachCalls;
use crate::scouting::{ScoutCalls, scouting};
use crate::step::{active, combat_step, duel_able, enemy};
use crate::target_class::target_class;
use crate::valid::{ValidCalls, damage_0_approx};
use crate::vt::master_d2;

pub(super) fn unsupported<T>(what: &str) -> R<T> {
    missing(format!("unsupported {what}"))
}

impl BattleEnv<'_> {
    /// A unit's slow list: a count and up to 16 entries of {percent, remaining, delay}.
    fn slow_entries(&self, obj: Ptr) -> R<Vec<[i32; 3]>> {
        let rec = self.m.img.synth.get(&(obj | 4)).filter(|o| o.pool == SLOW_LIST && o.bytes.len() >= 0xd0);
        let own = self.slows.iter().filter(|a| self.run_lists() && !a.hp && a.obj == obj);
        let Some(b) = with_queued(rec.map(|o| &o.bytes[..]), own) else {
            return missing("status +0x108 without a SlowList record");
        };
        // An object's own tick reads its slow list after that list has advanced.
        Ok(if self.hatch_births { ticked(&b) } else { entries(&b) })
    }

    pub(super) fn run_lists(&self) -> bool {
        self.births || self.hatch_births
    }
}

impl TickCalls for BattleEnv<'_> {
    fn slow(&mut self, obj: Ptr) -> R<i32> {
        let entries = self.slow_entries(obj)?;
        Ok(entries.iter().filter(|e| e[2] < 1).map(|e| e[0]).fold(0, i32::max))
    }
    fn slow_remaining(&mut self, obj: Ptr) -> R<i32> {
        Ok(self.slow_entries(obj)?.iter().map(|e| e[1]).fold(0, i32::max))
    }
    fn reduced(&mut self, hp: Ptr) -> R<bool> {
        Ok(crate::pierce_victim::reduction(self, hp)? > 0)
    }
    fn forced_re_pick(&mut self, combat: Ptr) -> R<()> {
        crate::reveal::forced_re_pick(self, combat)
    }
    fn pick(&mut self, combat: Ptr) -> R<()> {
        combat_step(self, combat, false)
    }
    /// A wave hits each victim once: the victim counts as hit when its movement's sweep ids already held this wave's
    /// id.
    fn hit_once(&mut self, p: Ptr, obj: Ptr) -> R<bool> {
        if let Ok(v) = crate::air_sweeper::hit_once_has(self, p, obj) {
            return Ok(v);
        }
        self.fallbacks.push("hit-once list <- victim sweep ids at t".into());
        let id = self.i32(p, 0x30, "proj+0x30 id")? as u32;
        let mov = crate::object::movement_getter(self, obj)?;
        let Some(o) = self.hp_t.and_then(|t| t.objs.get(&mov)).filter(|o| o.bytes.len() >= 0x40) else {
            return missing("hit-once list (not recorded; victim movement not at t)");
        };
        Ok((0..3).any(|k| u32::from_le_bytes(o.bytes[0x34 + 4 * k..0x38 + 4 * k].try_into().unwrap()) == id))
    }
    fn hit_once_add(&mut self, p: Ptr, obj: Ptr) -> R<()> {
        crate::air_sweeper::hit_once_push(self, p, obj).or(Ok(()))
    }
    fn kill_cooldown_override(&mut self, m: Ptr) -> R<i32> { crate::ability::kill_cooldown_override(self, m) }
    fn stage(&mut self, f: impl FnOnce(&mut Self) -> R<()>) -> R<()> { self.attempt(f) }
    fn group_candidates(&mut self, c: Ptr, f: bool) -> R<Vec<Ptr>> { self.live_team(c, f) }
    fn wind_up_override(&mut self, m: Ptr) -> R<i32> { crate::ability::wind_up_override(self, m) }
    fn burst_override(&mut self, m: Ptr, p: i32) -> R<i32> { crate::ammo::burst_override(self, m, p) }
    fn ammo_override(&mut self, m: Ptr) -> R<i32> { crate::ammo::ammo_override(self, m) }
    fn multi_override(&mut self, mods: Ptr, p: i32) -> R<i32> {
        use crate::ability::{multi_hits_target, multi_targets, timed_num_multi_targets};
        match p {
            0x65 => multi_targets(self, mods).map(i32::from),
            0x66 => timed_num_multi_targets(self, mods),
            0x67 => multi_hits_target(self, mods).map(i32::from),
            _ => unsupported(&format!("multi-target override (property {p:#x})")),
        }
    }
    fn reset_override(&mut self, _: Ptr) -> R<bool> { unsupported("no IncreasingDamage override") }
    fn fire(&mut self, combat: Ptr, slot: u32, new_target: bool, alt: bool) -> R<()> {
        crate::fire::fire(self, combat, slot, new_target, alt)
    }
    fn alliance_alert(&mut self, victim: Ptr, shooter: Ptr) -> R<()> {
        crate::alliance_alert::alliance_alert(self, victim, shooter)
    }
    fn projectiles(&mut self, data: Ptr, alt: bool) -> R<Projectiles> { super::env_fire::projectiles(&self.m, data, alt) }
    fn shot(&mut self, c: Ptr, t: Ptr, p: Projectile, k: i32, n: i32) -> R<()> { super::env_shot::shot_hook(self, c, t, p, k, n) }
    fn spells(&mut self) -> R<Vec<Ptr>> { Ok(super::env_fire::spells(&self.m)) }
    fn spell_level_word(&mut self, spell: Ptr, off: u64, level: i32, what: &str) -> R<i32> {
        let data = self.ptr(spell, 0x18, "spell+0x18 data")?;
        self.m.data_level(data, off, level.max(0) as usize, what).map(|v| v as i32)
    }
    fn damage2_land(&mut self, combat: Ptr, slot: u32) -> R<()> {
        if let Err(m) = self.attempt(|e| crate::damage2::damage2_land(e, combat, slot)) {
            self.fallbacks.push(format!("Damage2 landing skipped: {}", m.0));
        }
        let s = combat + 4 * slot as u64;
        self.set_i32(s, 0x418, -1, "+0x418 Damage2 x (landed)")?;
        self.set_i32(s, 0x440, -1, "+0x440 Damage2 y (landed)")
    }
    fn summon_troop(&mut self, combat: Ptr, owner: Ptr) -> R<()> {
        if self.births { self.plan_summon(combat, owner) } else { self.copied("troop summon") }
    }
    fn merge(&mut self, combat: Ptr, t: Ptr) -> R<()> {
        if self.births { self.plan_merge(combat, t) } else { self.copied("troop merge") }
    }
    fn spawn_on_landing(&mut self, src: Ptr, x: i32, y: i32) -> R<()> {
        if self.births { self.plan_landing(src, x, y) } else { self.copied("SpawnOnAttack") }
    }
    fn summon_limit(&mut self, combat: Ptr) -> R<()> {
        if self.births { self.summon_limit_port(combat) } else { self.copied("summon limit") }
    }
    // vt+0xb0 / +0x30 on the render object are visual
    fn consume_debris(&mut self, obj: Ptr) -> R<()> {
        if self.births { self.write(obj + 0x241, 1, 1, "building+0x241 consumed") } else { self.copied("consume debris") }
    }
    fn becoming_targetable(&mut self, mods: Ptr) -> R<()> {
        if !self.births {
            return self.copied("ActiveOnBecomingTargetable");
        }
        self.attempt(|e| crate::ability_update::becoming_targetable(e, mods))
    }
    /// A strike that stops on a missing input is rolled back alone: the hit's words stay unwritten (queue rows of
    /// the hitpoint fields) and fire goes on with the combat words.
    fn heal_blocked(&mut self, hp: Ptr) -> R<bool> { crate::hit::heal_blocked(self, hp) }
    fn strike(&mut self, combat: Ptr, target: Ptr) -> R<()> {
        if let Err(m) = self.attempt(|e| crate::strike::strike(e, combat, target)) {
            self.fallbacks.push(format!("zone strike skipped: {}", m.0));
        }
        Ok(())
    }
    fn self_hit(&mut self, owner: Ptr, dmg: i32) -> R<()> {
        if let Err(m) = self.attempt(|e| crate::hit::self_hit(e, owner, dmg)) {
            self.fallbacks.push(format!("zone self hit skipped: {}", m.0));
        }
        Ok(())
    }
    fn chain_hops(&mut self, combat: Ptr) -> R<()> { BattleEnv::chain_hops(self, combat) }
    fn chain_hit(&mut self, combat: Ptr, target: Ptr) -> R<()> { self.chain_strike(combat, target) }
    fn area_strike(&mut self, combat: Ptr, target: Ptr) -> R<()> {
        if let Err(m) = self.attempt(|e| crate::strike::area_strike(e, combat, target)) {
            self.fallbacks.push(format!("zone area strike skipped: {}", m.0));
        }
        Ok(())
    }
}

impl BattleEnv<'_> {
    pub(super) fn copied(&mut self, what: &str) -> R<()> {
        self.fallbacks.push(format!("{what} unsupported: left out"));
        Ok(())
    }
}

impl ValidCalls for BattleEnv<'_> {
    fn damage_0(&mut self, combat: Ptr) -> R<i32> { damage_0_approx(self, combat) }
    fn immunity_class(&mut self, o: Ptr) -> R<u32> { target_class(self, o) }
    fn duel_able_foe_test(&mut self, c: Ptr, t: Ptr) -> R<bool> { duel_able(self, c, t) }
    fn enemy_test(&mut self, h: Ptr, o: Ptr) -> R<bool> { enemy(self, h, o) }
    fn in_range(&mut self, c: Ptr, t: Ptr, p: i32) -> R<bool> { range::in_range(self, c, t, p) }
    fn scouting(&mut self, gm: Ptr) -> R<bool> { scouting(self, gm) }
}

impl ScoutCalls for BattleEnv<'_> {
    /// The free-run sets are war replays: the home avatar is a player's, never an NPC.
    fn npc_seconds(&mut self, _: Ptr) -> R<i32> { Ok(0) }
    /// vt+0xb8 "is client avatar" (collector_loot.md, G): a player's avatar answers yes.
    fn home_vt_b8(&mut self, _: Ptr) -> R<bool> { Ok(true) }
}

impl BucketCalls for BattleEnv<'_> {}

impl InsertCalls for BattleEnv<'_> {
    fn master_alive(&mut self, master: Ptr) -> R<bool> { active(self, master) }
    fn pet_key(&mut self, flies: bool, cand: Ptr, master: Ptr) -> R<i32> { master_d2(self, flies, cand, master) }
    fn first_projectile_pulls(&mut self, _: Ptr, alt: bool) -> R<bool> { projectile_pulls(&self.m, alt) }
    fn pull_slot(&mut self, cand: Ptr) -> R<bool> {
        if self.get_type(cand)? == 0 { Ok(false) } else { crate::step::is_siege(self, cand) }
    }
    fn ability_projectile_pulls(&mut self, mods: Ptr) -> R<bool> {
        Ok(ability_projectile(self, mods, 0)?.is_some_and(|p| p.pull))
    }
}

impl AbilityCalls for BattleEnv<'_> {
    fn ability_projectiles(&mut self, ab: Ptr) -> R<Projectiles> {
        let sad = self.ptr(ab, 0x10, "ability+0x10 SpecialAbilityData")?;
        let level = self.i32(ab, 0x58, "ability+0x58 level")?.max(0) as usize;
        super::env_fire::ability_projectiles(&self.m, sad, level)
    }
    fn ability_on_activation(&mut self, ab: Ptr) -> R<Option<Projectile>> {
        let sad = self.ptr(ab, 0x10, "ability+0x10 SpecialAbilityData")?;
        let level = self.i32(ab, 0x58, "ability+0x58 level")?.max(0) as usize;
        super::env_fire::ability_on_activation(&self.m, sad, level)
    }
    fn ability_tick_update(&mut self, ab: Ptr) -> R<bool> {
        if !self.births {
            return Ok(false);
        }
        match self.attempt(|e| crate::ability_update::update(e, ab)) {
            Ok(()) => Ok(true),
            Err(m) => {
                // no ": " in the key: Tally::fallbacks keeps only the text before it
                self.fallbacks.push(format!("sub-tick ability update -> partial ({})", m.0.replace(": ", " - ")));
                Ok(false)
            }
        }
    }
    fn ability_leap(&mut self, ch: Ptr, ms: i32) -> R<()> {
        self.attempt(|e| crate::bunker::start_leap_marked(e, ch, ms))
    }
    fn ability_kill(&mut self, hp: Ptr) -> R<()> {
        if !self.births {
            return missing("unsupported lethal hit (property=0x38)");
        }
        self.attempt(|e| crate::pierce_victim::lethal_hit(e, hp))
    }
    fn ability_health(&mut self, hp: Ptr) -> R<()> {
        if !self.births {
            return missing("unsupported activation (property=0x3e)");
        }
        self.attempt(|e| crate::hp_override::health_override(e, hp))
    }
    fn dash_end(&mut self, owner: Ptr) -> R<()> { crate::ability_deactivate::dash_end(self, owner) }
    fn dash_pets(&mut self, owner: Ptr) -> R<()> { crate::ability_deactivate::dash_pets(self, owner) }
    fn attach_follow(&mut self, ab: Ptr) -> R<()> {
        self.attempt(|e| crate::attach_follow::attach_follow(e, ab))
    }
    fn recall_open(&mut self, ab: Ptr) -> R<()> {
        crate::hero_recall::open(self, ab)
    }
    fn recall_shut(&mut self, ab: Ptr) -> R<()> {
        crate::hero_recall::close(self, ab)
    }
    fn charge_burst(&mut self, ab: Ptr, pct: i32) -> R<()> { crate::barrier::burst(self, ab, pct) }
    /// The granted ability is queued and built after the stage.
    fn grant_ability(&mut self, g: crate::ability_grant::Grant) -> R<()> {
        match self.grants.as_mut() {
            Some(v) => {
                v.push(g);
                Ok(())
            }
            None => crate::mem::missing("unsupported ability grants (no allocator here)"),
        }
    }
}

impl ReachCalls for BattleEnv<'_> {
    fn blocked_tile_object(&mut self, _: Ptr, tx: i32, ty: i32) -> R<Ptr> { emulated_blocked_tile(&mut self.m, tx, ty) }
}
