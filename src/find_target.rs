//! Target selection for one attack slot of a character or building. Not used by the simulation yet.
use super::ability::{fight_with_groups, fixed_targeting, immunity_check};
use super::mem::{Ptr, R};
use super::object::{can_move, combat_getter, hitpoint_getter, hp_0_test, modifier_lookup};
use super::valid::{ValidCalls, healer_data, valid};

/// Offsets of the smart healer and sticky building target switches in the game globals.
pub const G_USE_SMARTER_HEALER: u64 = 0x91;
pub const G_STICK_TO_TARGETED: u64 = 0x55c;


/// `set` is None when the call assigns no target, and a target of 0 clears the slot. `foe` is the opposing unit's
/// assignment in a duel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindTarget {
    pub set: Option<Ptr>,
    pub foe: Option<(Ptr, Ptr)>,
    pub master_cleared: bool,
}

/// Parts of target selection supplied by the caller, each returning `Missing` when it has no answer.
pub trait FindTargetCalls: ValidCalls {
    fn ability_preferred_target(&mut self, modifiers: Ptr) -> R<Ptr>;
    fn fight_with_groups_pick(&mut self, combat: Ptr, slot: u32, old: Ptr) -> R<bool>;
    fn movement_override_start(&mut self, combat: Ptr, x: i32, y: i32) -> R<()>;
    fn special_target_scan(&mut self, combat: Ptr, group: i32) -> R<Ptr>;
    fn vcall_118(&mut self, obj: Ptr) -> R<bool>; // GameObject vt+0x118
    fn layer_test(&mut self, combat: Ptr, obj: Ptr) -> R<bool>;
    fn smart_healer(&mut self, combat: Ptr) -> R<Ptr>;
    fn worker_manager(&mut self, level: Ptr) -> R<Ptr>;
    fn builder_task(&mut self, x: Ptr, key: Ptr) -> R<Ptr>;
    fn untargetable_test(&mut self, obj: Ptr) -> R<bool>;
    fn vcall_240(&mut self, shared: Ptr, obj: Ptr) -> R<()>; // shared component vt+0x240
    fn preferred_target_pick(&mut self, combat: Ptr) -> R<Ptr>;
    fn vcall_38(&mut self, data: Ptr) -> R<i32>; // PreferredTarget data vt+0x38 (class type)
    fn wall_pick(&mut self, combat: Ptr) -> R<Ptr>;
    fn gather_key(&mut self, combat: Ptr, slot: u32, old: Ptr, stick: bool) -> R<Ptr>;
    fn choose(&mut self, list: Ptr, combat: Ptr) -> R<Ptr>;
    fn d2_key(&mut self, combat: Ptr, target: Ptr) -> R<i32>;
    fn duel_pick(&mut self, combat: Ptr, target: Ptr) -> R<Ptr>;
}

fn set(target: Ptr) -> R<FindTarget> {
    Ok(FindTarget { set: Some(target), ..Default::default() })
}

fn keep() -> R<FindTarget> {
    Ok(FindTarget::default())
}

/// True for a unit that heals rather than damages.
pub fn smart_healer_gate(c: &mut impl FindTargetCalls, combat: Ptr) -> R<bool> {
    Ok(c.damage_0(combat)? <= 0 && healer_data(c, combat)?)
}

/// Only a grouped character with the matching ability scans its group.
pub fn special_target_override(c: &mut impl FindTargetCalls, combat: Ptr) -> R<Ptr> {
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    if c.get_type(owner)? != 1 {
        return Ok(0);
    }
    let group = c.i32(owner, 0x1f0, "char+0x1f0 group")?;
    if group < 0 {
        return Ok(0);
    }
    let m = modifier_lookup(c, owner)?;
    if m == 0 || !immunity_check(c, m,0x78)? {
        return Ok(0);
    }
    c.special_target_scan(combat, group)
}

/// The combat's preferred target class, or one granted by an ability.
pub fn combat_ability_object(c: &mut impl FindTargetCalls, combat: Ptr) -> R<Ptr> {
    let preferred = c.ptr(combat, 0x230, "combat+0x230 PreferredTarget")?;
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let m = modifier_lookup(c, owner)?;
    if m == 0 || !immunity_check(c, m,0x12)? {
        return Ok(preferred);
    }
    c.ability_preferred_target(m)
}

pub fn find_target(c: &mut impl FindTargetCalls, combat: Ptr, slot: u32, old: Ptr, flag: bool) -> R<FindTarget> {
    let forced = c.ptr(combat, 0x4b0, "combat+0x4b0 forced")?;
    if forced != 0 && hp_0_test(c, forced)? {
        return set(forced);
    }
    if c.u8(combat, 0x4b8, "combat+0x4b8 override running")? != 0 {
        return keep();
    }
    if c.i32(combat, 0x4bc, "combat+0x4bc override cooldown")? > 0 {
        return keep();
    }
    let pending = c.ptr(combat, 0x4c0, "combat+0x4c0 override order")?;
    if pending != 0 {
        let x = c.i32(pending, 0, "order+0x0 x")?;
        let y = c.i32(pending, 4, "order+0x4 y")?;
        c.movement_override_start(combat, x, y)?;
        return keep();
    }
    // Fighting with groups does not apply to team 1.
    let owner = c.ptr(combat, 8, "combat+0x8 owner")?;
    let hp = hitpoint_getter(c, owner)?;
    if hp == 0 || c.i32(hp, 0x14, "hitpoint+0x14 team")? != 1 {
        let m = modifier_lookup(c, owner)?;
        let groups = if m != 0 && immunity_check(c, m,0x26)? {
            fight_with_groups(c, m)?
        } else {
            c.u8(combat, 0x2a4, "combat+0x2a4 fight with groups")? != 0
        };
        if groups && c.fight_with_groups_pick(combat, slot, old)? {
            return keep();
        }
    }
    let m = modifier_lookup(c, owner)?;
    if m != 0 && fixed_targeting(c, m)? {
        return keep();
    }
    let special = special_target_override(c, combat)?;
    if special != 0 {
        return set(special);
    }
    let mut master_cleared = false;
    let builder = c.ptr(combat, 0x4a0, "combat+0x4a0 builder hut")?;
    if builder != 0 {
        if c.u8(combat, 0x2a5, "combat+0x2a5 builder hold")? != 0 {
            return keep();
        }
        let level = c.ptr(owner, 8, "obj+0x8 level")?;
        let x = c.ptr(level, 0x58, "level+0x58")?;
        if c.scouting(x)? {
            let y = c.worker_manager(level)?;
            if y != 0 {
                let obj = c.builder_task(y, builder)?;
                if obj != 0 && c.get_type(obj)? != 8 {
                    return set(obj);
                }
            }
        }
        if old != 0 && c.untargetable_test(old)? {
            let shared = c.ptr(owner, 0x10, "obj+0x10 shared component")?;
            if shared != 0 {
                c.vcall_240(shared, old)?;
            }
        }
    } else if smart_healer_gate(c, combat)? {
        // Healers keep a live, reachable master, else the smart healer picks.
        let master = c.ptr(combat, 0x498, "combat+0x498 master")?;
        if master != 0 && c.vcall_118(master)? {
            if c.layer_test(combat, master)? {
                return set(master);
            }
            master_cleared = true;
        }
        if c.global_u8(G_USE_SMARTER_HEALER)? != 0 {
            let ally = c.smart_healer(combat)?;
            if ally == 0 || !valid(c, combat,ally)? {
                return Ok(FindTarget { master_cleared, ..Default::default() });
            }
            return Ok(FindTarget { set: Some(ally), master_cleared, ..Default::default() });
        }
    }
    let done = |set: Option<Ptr>| -> R<FindTarget> { Ok(FindTarget { set, master_cleared, ..Default::default() }) };
    let data = c.ptr(combat, 0x18, "combat+0x18 data")?;
    if c.u8(data, 0x104, "data+0x104 PreferredTargetNoTargeting")? != 0
        && c.ptr(combat, 0x498, "combat+0x498 master")? == 0
    {
        let p = c.preferred_target_pick(combat)?;
        if p != 0 && valid(c, combat,p)? {
            return done(Some(p));
        }
    }
    // Wall preference, as for Wall Breakers.
    if c.u8(combat, 0x27d, "combat+0x27d wall preference gate")? == 0 {
        let preferred = c.ptr(combat, 0x230, "combat+0x230 PreferredTarget")?;
        if preferred != 0
            && c.vcall_38(preferred)? == 6
            && c.u8(preferred, 0x71, "PreferredTarget+0x71")? != 0
        {
            let w = c.wall_pick(combat)?;
            if w != 0 && valid(c, combat,w)? {
                return done(Some(w));
            }
        }
    }
    let stick = c.global_u8(G_STICK_TO_TARGETED)? != 0 && flag;
    let direct = c.gather_key(combat, slot, old, stick)?;
    if direct != 0 {
        return done(Some(direct));
    }
    let a = c.choose(combat + 0xb0, combat)?;
    if a != 0 && (can_move(c, combat)? || c.in_range(combat, a, 100)?) {
        return done(Some(a));
    }
    let b = c.choose(combat + 0xd0, combat)?;
    if b != 0 && (can_move(c, combat)? || c.in_range(combat, b, 100)?) {
        if !c.duel_able_foe_test(combat, b)? {
            return done(Some(b));
        }
        if combat_ability_object(c, combat)? == 0 {
            let near = c.choose(combat + 0xf0, combat)?;
            if near != 0 && c.d2_key(combat, near)? < c.d2_key(combat, b)? {
                return done(Some(near));
            }
        }
        let duel = c.duel_pick(combat, b)?;
        if duel != 0 {
            let mut out = FindTarget { set: Some(duel), master_cleared, ..Default::default() };
            if duel == b {
                let foe = combat_getter(c, b)?;
                if foe != 0 {
                    out.foe = Some((foe, owner));
                }
            }
            return Ok(out);
        }
    }
    // The nearest of the fallback list. None clears the slot.
    let c_pick = c.choose(combat + 0xf0, combat)?;
    done(Some(c_pick))
}
