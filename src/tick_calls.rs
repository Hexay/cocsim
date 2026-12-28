//! Calls the combat tick makes outside itself: ability overrides and effects on objects beyond the combat component.
use super::ability_projectile::AbilityCalls;
use super::fire_aim::{Projectile, Projectiles};
use super::mem::{Ptr, R};
use super::step::StepCalls;

pub trait TickCalls: StepCalls + AbilityCalls + Sized {
    /// Largest slow percent among the entries whose delay has run out.
    fn slow(&mut self, obj: Ptr) -> R<i32>;
    /// Longest remaining slow time, 0 for none.
    fn slow_remaining(&mut self, obj: Ptr) -> R<i32>;
    /// True while any damage reduction is active.
    fn reduced(&mut self, hp: Ptr) -> R<bool>;
    fn pick(&mut self, combat: Ptr) -> R<()>;
    fn kill_cooldown_override(&mut self, mods: Ptr) -> R<i32>;
    /// Runs one stage of the tick; a driver may undo the stage's writes when it stops on a missing input.
    fn stage(&mut self, f: impl FnOnce(&mut Self) -> R<()>) -> R<()>;
    fn wind_up_override(&mut self, mods: Ptr) -> R<i32>;
    fn burst_override(&mut self, mods: Ptr, prop: i32) -> R<i32>;
    fn ammo_override(&mut self, mods: Ptr) -> R<i32>;
    fn multi_override(&mut self, mods: Ptr, prop: i32) -> R<i32>;
    fn reset_override(&mut self, mods: Ptr) -> R<bool>;
    /// Alerts allies when a unit is hit. Does nothing unless the caller implements it.
    fn alliance_alert(&mut self, victim: Ptr, shooter: Ptr) -> R<()>;
    /// Makes attackers in range pick again when a defense wakes up.
    fn forced_re_pick(&mut self, combat: Ptr) -> R<()>;
    /// The attack itself. A caller may tag its writes.
    fn fire(&mut self, combat: Ptr, slot: u32, new_target: bool, alt: bool) -> R<()>;
    fn self_hit(&mut self, owner: Ptr, dmg: i32) -> R<()>;
    /// The projectile list and HP steps of the attacker's item data.
    fn projectiles(&mut self, data: Ptr, alt: bool) -> R<Projectiles>;
    /// Shot `k` of `n` of the projectile loop: creates the projectile (shot.rs) where the driver adds objects.
    fn shot(&mut self, combat: Ptr, t: Ptr, p: Projectile, k: i32, n: i32) -> R<()>;
    fn spells(&mut self) -> R<Vec<Ptr>>;
    fn spell_level_word(&mut self, spell: Ptr, off: u64, level: i32, what: &str) -> R<i32>;
    /// Lands the `Damage2` area hit of a slot.
    fn damage2_land(&mut self, combat: Ptr, slot: u32) -> R<()>;
    /// Spawns the `SummonTroop` at the owner.
    fn summon_troop(&mut self, combat: Ptr, owner: Ptr) -> R<()>;
    /// Merges the owner with its partner `t`. Needs an allocator.
    fn merge(&mut self, combat: Ptr, t: Ptr) -> R<()>;
    /// A `SpawnOnAttack` projectile landed at (x, y).
    fn spawn_on_landing(&mut self, src: Ptr, x: i32, y: i32) -> R<()>;
    /// The owner dies at its `SummonLifetimeLimit`.
    fn summon_limit(&mut self, combat: Ptr) -> R<()>;
    /// The summon consumed this debris building.
    fn consume_debris(&mut self, obj: Ptr) -> R<()>;
    /// `ActiveOnBecomingTargetable` abilities.
    fn becoming_targetable(&mut self, mods: Ptr) -> R<()>;
    /// Whether healing is blocked on the target.
    fn heal_blocked(&mut self, hp: Ptr) -> R<bool>;
    fn strike(&mut self, combat: Ptr, target: Ptr) -> R<()>;
    fn area_strike(&mut self, combat: Ptr, target: Ptr) -> R<()>;
    /// The Air Sweeper wave's hit-once list [proj +0x290] holds `obj`.
    fn hit_once(&mut self, p: Ptr, obj: Ptr) -> R<bool>;
    /// The append to the hit-once list.
    fn hit_once_add(&mut self, p: Ptr, obj: Ptr) -> R<()>;
    /// Advances chain attack hops.
    fn chain_hops(&mut self, combat: Ptr) -> R<()>;
    /// Starts the chain after a direct strike with `ChainAttackDistance`.
    fn chain_hit(&mut self, combat: Ptr, target: Ptr) -> R<()>;
    /// Candidates for target groups: enemies, or the owner's team.
    fn group_candidates(&mut self, combat: Ptr, friendly: bool) -> R<Vec<Ptr>>;
}
