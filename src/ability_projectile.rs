//! Picks the projectile an active ability substitutes, which may vary with the target's max HP or type.
use super::ability::ability_active_with_property;
use super::combat_item_type::is_combat_item_type;
use super::fire_aim::{Projectile, Projectiles};
use super::mem::{Mem, Ptr, R, missing};
use super::object::{hitpoint_getter, modifier_lookup};
use super::target_tests::is_hero;

pub trait AbilityCalls: Mem {
    /// The Projectile list and its variant steps of ability `ab`'s level data.
    fn ability_projectiles(&mut self, ab: Ptr) -> R<Projectiles>;
    /// Level data +0x1f0 ProjectileOnActivation of ability `ab` (None = null).
    fn ability_on_activation(&mut self, ab: Ptr) -> R<Option<Projectile>>;
    /// Runs the full update for one ability. False means it did not run and the partial boost update follows.
    fn ability_tick_update(&mut self, ab: Ptr) -> R<bool>;
    /// The leap needs the tile map.
    fn ability_leap(&mut self, ch: Ptr, ms: i32) -> R<()>;
    fn ability_kill(&mut self, hp: Ptr) -> R<()>;
    fn ability_health(&mut self, hp: Ptr) -> R<()>;
    /// Needs both the movement and the pets.
    fn dash_end(&mut self, owner: Ptr) -> R<()>;
    fn dash_pets(&mut self, owner: Ptr) -> R<()>;
    fn attach_follow(&mut self, ab: Ptr) -> R<()>;
    /// Needs the unit gathering and object lists.
    fn recall_open(&mut self, ab: Ptr) -> R<()>;
    fn recall_shut(&mut self, ab: Ptr) -> R<()>;
    /// Releasing an absorbed charge needs a spell allocator.
    fn charge_burst(&mut self, ab: Ptr, pct: i32) -> R<()>;
    /// The new ability needs an allocator.
    fn grant_ability(&mut self, g: super::ability_grant::Grant) -> R<()>;
}

/// A hero's shot projectile is replaced by the on-activation projectile of an active ability.
pub fn activation_projectile(c: &mut impl AbilityCalls, owner: Ptr, p: Projectile) -> R<Projectile> {
    if c.get_type(owner)? != 1 || !is_hero(c, owner)? {
        return Ok(p);
    }
    let mods = modifier_lookup(c, owner)?;
    if mods == 0 {
        return Ok(p);
    }
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if let Some(v) = c.ability_on_activation(ab)? {
            if ability_active_with_property(c, ab, 9)? {
                return Ok(v);
            }
        }
    }
    Ok(p)
}

/// None means no ability projectile. The caller has already seen an active ability that can supply one.
pub fn ability_projectile(c: &mut impl AbilityCalls, mods: Ptr, t: Ptr) -> R<Option<Projectile>> {
    for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
        if ability_active_with_property(c, ab, 9)? {
            let p = c.ability_projectiles(ab)?;
            return pick(c, &p, t);
        }
    }
    Ok(None)
}

fn pick(c: &mut impl Mem, p: &Projectiles, t: Ptr) -> R<Option<Projectile>> {
    if p.list.is_empty() {
        return Ok(None);
    }
    let mut k = 0;
    if t != 0 {
        if !p.by_type.is_empty() {
            for (i, &ty) in p.by_type.iter().enumerate() {
                if is_combat_item_type(c, t, ty)? {
                    k = if i + 1 < p.list.len() { i + 1 } else { 0 };
                    break;
                }
            }
            return p.list.get(k).copied().map_or_else(|| missing("ability projectile variant past the Projectile list"), Ok);
        }
        let hp = hitpoint_getter(c, t)?;
        if hp != 0 {
            let max = c.i32(hp, 0x1c, "hitpoint+0x1c max hp")?;
            k = p.hp_steps.iter().position(|&s| max < s.wrapping_mul(100)).unwrap_or(p.hp_steps.len());
        }
    }
    match p.list.get(k) {
        Some(e) => Ok(*e),
        None => missing("ability projectile variant past the Projectile list"),
    }
}
