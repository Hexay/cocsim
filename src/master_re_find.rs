//! What a pet does when its hero dies. Each of its abilities reacts, then the pet either moves to the nearest live hero
//! of its team or boosts itself.
use super::ability_activate::lv_u8;
use super::ability_arrow::ArrowCalls;
use super::ability_deactivate::deactivate;
use super::ability_update::{may_activate, update};
use super::boost_aura::Boost;
use super::char_ctor::clevel;
use super::mem::{Mem, Ptr, R};
use super::object::{hitpoint_getter, hp_0_test, modifier_lookup};
use super::target_tests::is_hero;
use super::vt;

/// The spell a pet casts when its hero dies, read only as set or unset.
const DEATH_SPELL: u64 = 0x470;
/// Per-level pseudo columns of the death spell: radius, speed boosts, damage and attack speed boosts, boost time and
/// whether the boost is linked to poison.
const BOOST_SELF: u64 = 0x810;

pub trait ReFindCalls: Mem {
    fn level_boost(&mut self, obj: Ptr, b: &Boost) -> R<()>;
    /// The village's character list (level +0x68 + 8·level +0x490, +8) in list order.
    fn characters(&mut self, pet: Ptr) -> R<Vec<Ptr>>;
    /// GameObject vt+0x118.
    fn active(&mut self, obj: Ptr) -> R<bool>;
    fn master_died(&mut self, ab: Ptr) -> R<()>;
}

/// Returns the pet's new master, or 0.
pub fn master_re_find(c: &mut impl ReFindCalls, combat: Ptr) -> R<Ptr> {
    let pet = c.ptr(combat, 8, "combat+0x8 owner")?;
    let data = c.ptr(pet, 0x18, "obj+0x18 data")?;
    let lvl = c.i32(pet, 0x140, "char+0x140 level")?;
    let mods = modifier_lookup(c, pet)?;
    if mods != 0 {
        for ab in c.ptr_list(mods, 0x18, 0x24, "abilities+0x18 list")? {
            c.master_died(ab)?;
        }
    }
    if clevel(c, data, 0x460, lvl, "CharacterData+0x460 HeroDeathAbilityLevel")? < 1 {
        return Ok(0);
    }
    match c.def_word(data, 0x458, "CharacterData+0x458 HeroDeathAbilityType")? {
        2 => nearest_hero(c, pet),
        0 if c.def_word(data, DEATH_SPELL, "CharacterData+0x470 HeroDeathAbilitySpell")? != 0 => {
            boost_self(c, pet, data, lvl).map(|_| 0)
        }
        _ => Ok(0),
    }
}

/// Uses the death spell level matching the ability level, capped at the spell's level count, and only boosts when that
/// spell has no radius.
fn boost_self(c: &mut impl ReFindCalls, pet: Ptr, data: Ptr, lvl: i32) -> R<()> {
    let mut w = |off: u64, what: &str| clevel(c, data, BOOST_SELF + off, lvl, what).map(|v| v as i32);
    if w(0, "BoostSelf Radius")? != 0 {
        return Ok(());
    }
    let b = Boost {
        speed: w(4, "BoostSelf SpeedBoost")?,
        speed2: w(8, "BoostSelf SpeedBoost2")?,
        damage: w(0xc, "BoostSelf DamageBoostPercent")?,
        attack_speed: w(0x10, "BoostSelf AttackSpeedBoost")?,
        ticks: w(0x14, "BoostSelf BoostTimeMS")? / 16,
        linked: w(0x18, "BoostSelf BoostLinkedToPoison")? != 0,
        mov_slot: 2,
        slot: 2,
    };
    c.level_boost(pet, &b)
}

/// An active ability that is flagged to switch off and may activate is deactivated before the ability updates.
pub fn master_died(c: &mut impl ArrowCalls, ab: Ptr) -> R<()> {
    c.write(ab + 0xd2, 1, 1, "ability+0xd2 master dead")?;
    if lv_u8(c, ab, 0x1b8)? != 0 && may_activate(c, ab)? && c.u8(ab, 0xca, "ability+0xca active")? != 0 {
        deactivate(c, ab)?;
    }
    update(c, ab)
}

fn team(c: &mut impl Mem, obj: Ptr) -> R<i32> {
    let hp = hitpoint_getter(c, obj)?;
    c.i32(hp, 0x14, "hp+0x14 team")
}

fn nearest_hero(c: &mut impl ReFindCalls, pet: Ptr) -> R<Ptr> {
    let side = team(c, pet)?;
    let (px, py) = (vt::x(c, pet)?, vt::y(c, pet)?);
    let (mut best, mut d_best) = (0, i32::MAX);
    for h in c.characters(pet)? {
        if !is_hero(c, h)? || !hp_0_test(c, h)? || !c.active(h)? {
            continue;
        }
        if team(c, h)? != side || c.u8(h, 0x18f, "char+0x18f mirror copy")? != 0 {
            continue;
        }
        let (dx, dy) = (vt::x(c, h)?.wrapping_sub(px), vt::y(c, h)?.wrapping_sub(py));
        let d = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
        if d < d_best {
            (best, d_best) = (h, d);
        }
    }
    Ok(best)
}
